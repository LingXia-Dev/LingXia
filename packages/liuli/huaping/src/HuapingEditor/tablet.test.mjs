import { test } from 'node:test';
import assert from 'node:assert/strict';
import { layBoard } from '../testing/harness.mjs';
import { byId, shape } from '../testing/make.mjs';
import { alive, device, drag, fileOf, middleOf, open, seeded, surface, tap } from '../testing/board.mjs';

const UPRIGHT = { width: 820, height: 1106 };
const SIDEWAYS = { width: 1180, height: 746 };
const tablet = (viewport = UPRIGHT) => ({ sizeClass: 'regular', pointer: 'coarse', viewport });
const finger = { pointerType: 'touch', ...UPRIGHT };
const pen = { pointerType: 'pen', pressure: 0.5, ...UPRIGHT };
const drawingOf = source => source.getState().drawing;
const picked = source => [...source.getState().selectedIds].sort();
const isThere = (screen, testId) => screen.queryAll(node => node.testId === testId).length > 0;
const openTablet = async (source, size = UPRIGHT) => {
  const screen = await open(source, tablet(size));
  layBoard(screen, 'board', size.width, size.height);
  await screen.settle();
  return screen;
};
const isNear = ([ax, ay], [bx, by]) => assert.ok(Math.hypot(ax - bx, ay - by) < 1.5, `${ax}, ${ay} is not ${bx}, ${by}`);

test('a finger moves the paper from an empty place and a shape from its own, and a pen draws the box around several', async () => {
  const source = await seeded();
  const screen = await openTablet(source);
  const before = middleOf(screen, 'login');
  drag(screen, [60, 900], [160, 840], finger);
  await screen.settle();
  isNear(middleOf(screen, 'login'), [before[0] + 100, before[1] - 60]);
  assert.deepEqual(picked(source), []);

  const { x, y } = byId(drawingOf(source), 'login');
  const from = middleOf(screen, 'login');
  drag(screen, [from[0] - 30, from[1]], [from[0] - 30, from[1] + 90], finger);
  await screen.settle();
  assert.deepEqual(picked(source), ['login']);
  const moved = byId(drawingOf(source), 'login');
  assert.ok(moved.x === x && moved.y > y);

  drag(screen, [20, 1000], [800, 100], pen);
  await screen.settle();
  assert.ok(picked(source).length > 1, `${picked(source)}`);
  source.close();
});

test('what the board can do is behind More, upright and on its side, also where the tools do not all fit', async () => {
  const storage = device();
  for (const size of [{ width: 678, height: 900 }, UPRIGHT, SIDEWAYS]) {
    const source = await seeded({ key: `at ${size.width}`, storage });
    const screen = await openTablet(source, size);
    assert.ok(!isThere(screen, 'board-tool-keep'), 'no second place for it');
    const more = screen.getByTestId('board-tool-more');
    for (let node = more; node.testId !== 'board-tool'; node = node.parent) assert.notEqual(node.tag, 'scroll', 'it does not scroll away');
    screen.press(more);
    for (const id of ['board-menu-find', 'board-menu-selectAll', 'board-menu-fit', 'board-tool-keep']) assert.ok(isThere(screen, id), `${id} at ${size.width}`);
    // The boards after the first keep the tool because this one does.
    if (size.width === 678) screen.press(screen.getByTestId('board-tool-keep'));
    await screen.settle();
    screen.press(screen.getByTestId('board-tool-ellipse'));
    for (const top of [100, 200]) drag(screen, [500, top], [560, top + 40], { ...finger, ...size });
    await screen.settle();
    assert.equal(alive(source).filter(({ type }) => type === 'ellipse').length, 2);
    source.close();
  }
});

test('a small tablet has every tool too: the frame, the hand and the picture are behind More, which wears the one in use', async () => {
  const source = await seeded({ pickImage: async () => null, storage: device() });
  const size = { width: 600, height: 960 };
  const screen = await openTablet(source, size);
  screen.press(screen.getByTestId('board-tool-ellipse'));
  assert.ok(isThere(screen, 'board-style-panel-color'), 'the styles are beside the board, as on every tablet');
  assert.ok(!isThere(screen, 'board-tool-frame') && isThere(screen, 'board-tool-eraser'));
  assert.ok(!isThere(screen, 'board-tool-image') && !isThere(screen, 'board-tool-my-shapes'), 'nothing is cut at the end of the row');
  screen.press(screen.getByTestId('board-tool-more'));
  assert.ok(isThere(screen, 'board-tool-image') && isThere(screen, 'board-menu-openShelf'));
  screen.press(screen.getByTestId('board-tool-frame'));
  await screen.settle();
  assert.match(screen.getByTestId('board-tool-more').attributes?.['aria-label'] ?? JSON.stringify(screen.getByTestId('board-tool-more')), /Frame/);
  drag(screen, [60, 700], [260, 820], { ...finger, ...size });
  await screen.settle();
  assert.equal(alive(source).filter(({ type }) => type === 'frame').length, 1);
  source.close();
});

test('turning the tablet keeps the middle of what was looked at, and a keyboard does not move it', async () => {
  const source = await seeded();
  const screen = await openTablet(source);
  drag(screen, [60, 900], [160, 800], finger);
  await screen.settle();
  const upright = middleOf(screen, 'login');
  const off = [upright[0] - UPRIGHT.width / 2, upright[1] - UPRIGHT.height / 2];
  layBoard(screen, 'board', SIDEWAYS.width, SIDEWAYS.height);
  await screen.settle();
  isNear(middleOf(screen, 'login'), [SIDEWAYS.width / 2 + off[0], SIDEWAYS.height / 2 + off[1]]);
  const sideways = middleOf(screen, 'login');
  layBoard(screen, 'board', SIDEWAYS.width, 380);
  await screen.settle();
  isNear(middleOf(screen, 'login'), sideways);
  layBoard(screen, 'board', SIDEWAYS.width, SIDEWAYS.height);
  layBoard(screen, 'board', UPRIGHT.width, UPRIGHT.height);
  await screen.settle();
  isNear(middleOf(screen, 'login'), upright);
  source.close();
});

test('a narrower board beside another app keeps the tool, what is picked and the words being typed', async () => {
  const source = await seeded();
  const screen = await openTablet(source, SIDEWAYS);
  const [x, y] = middleOf(screen, 'login');
  tap(screen, [x - 30, y], 1, { ...finger, ...SIDEWAYS });
  await screen.settle();
  screen.press(screen.getByTestId('board-selection-text'));
  screen.type(screen.getByTestId('board-text'), 'Sign in here');
  layBoard(screen, 'board', 400, SIDEWAYS.height);
  await screen.settle();
  screen.press(screen.getByTestId('board-done'));
  await screen.settle();
  assert.ok(alive(source).some(({ originalText }) => originalText === 'Sign in here'));
  assert.deepEqual(picked(source), ['login']);
  screen.press(screen.getByTestId('board-tool-eraser'));
  layBoard(screen, 'board', SIDEWAYS.width, SIDEWAYS.height);
  await screen.settle();
  assert.equal(screen.getByTestId('board-tool-eraser').props.ariaPressed, 1);
  source.close();
});

test('a hand that rests before the pen leaves no mark, moves nothing, and every stroke is whole', async () => {
  const source = await seeded();
  const screen = await openTablet(source);
  const send = (phase, [x, y], how) => screen.pointer(surface(screen), { phase, x, y, ...how });
  const count = alive(source).length;
  screen.press(screen.getByTestId('board-tool-pen'));
  const login = middleOf(screen, 'login');
  // The very first stroke too, before the board knows that a pen is there.
  for (const top of [700, 760, 820]) {
    send('down', [600, 950], finger);
    send('move', [606, 953], finger);
    send('cancel', [606, 953], finger);
    send('down', [200, top], pen);
    for (let i = 1; i <= 6; i++) send('move', [200 + i * 20, top + (i % 2) * 8], pen);
    send('up', [320, top], { ...pen, taps: 0 });
    await screen.settle();
  }
  const strokes = alive(source).slice(count);
  assert.deepEqual(strokes.map(({ type }) => type), ['freedraw', 'freedraw', 'freedraw']);
  assert.ok(strokes.every(({ points }) => points.length >= 6));
  isNear(middleOf(screen, 'login'), login);

  // With the selection tool the hand may lie on a shape and slip.
  const { x, y } = byId(drawingOf(source), 'login');
  screen.press(screen.getByTestId('board-tool-select'));
  send('down', [login[0] - 30, login[1]], finger);
  send('move', [login[0] - 5, login[1] + 20], finger);
  send('cancel', [login[0] - 5, login[1] + 20], finger);
  await screen.settle();
  const now = byId(drawingOf(source), 'login');
  assert.deepEqual([now.x, now.y], [x, y]);

  // A finger that did move the paper has moved it, whatever comes next.
  send('down', [600, 950], finger);
  for (const by of [40, 80, 120]) send('move', [600 - by, 950], finger);
  send('cancel', [480, 950], finger);
  send('down', [200, 1000], pen);
  send('up', [200, 1000], { ...pen, taps: 1 });
  await screen.settle();
  isNear(middleOf(screen, 'login'), [login[0] - 120, login[1]]);
  source.close();
});

test('a hand that rests on two spots before the pen leaves the paper where it was, unless it zoomed', async () => {
  const source = await seeded();
  const screen = await openTablet(source);
  screen.press(screen.getByTestId('board-tool-pen'));
  const send = (phase, [x, y], timeStamp, by) => screen.pointer(surface(screen), { phase, x, y, timeStamp, ...by });
  const pinch = (phase, timeStamp, more) => screen.pinch(surface(screen), { phase, scale: 1, timeStamp, x: 620, y: 960, source: 'touch', ...UPRIGHT, ...more });
  const stroke = since => {
    send('down', [200, 800], since, pen);
    for (let i = 1; i <= 6; i++) send('move', [200 + i * 20, 800 + (i % 2) * 8], since + i * 16, pen);
    send('up', [320, 800], since + 120, { ...pen, taps: 0 });
  };
  const rest = (since, more) => {
    send('down', [600, 950], since, finger);
    send('cancel', [600, 950], since + 30, finger);
    // The board hears of the pinch only once a finger has moved.
    pinch('start', since + 46);
    pinch('move', since + 60, more);
    pinch('cancel', since + 90);
    stroke(since + 90);
    return screen.settle();
  };
  const count = alive(source).length;
  const login = middleOf(screen, 'login');
  // The very first stroke, then one long after the last.
  for (const since of [1000, 9000]) await rest(since, { scale: 1.1, panX: 14, panY: 6 });
  isNear(middleOf(screen, 'login'), login);
  assert.equal(alive(source).length, count + 2);
  await rest(20000, { scale: 1.8 });
  assert.ok(Math.hypot(middleOf(screen, 'login')[0] - login[0], middleOf(screen, 'login')[1] - login[1]) > 40, 'two fingers that did zoom have zoomed');
  assert.equal(alive(source).length, count + 3);
  source.close();
});

const handed = async (source, tool) => {
  const screen = await openTablet(source);
  screen.press(screen.getByTestId(`board-tool-${tool}`));
  await screen.settle();
  return { screen, send: (phase, [x, y], how, timeStamp) => screen.pointer(surface(screen), { phase, x, y, timeStamp, ...how }) };
};

test('a hand that slid and then lay still on two spots leaves the paper where it was', async () => {
  const source = await seeded();
  const { screen, send } = await handed(source, 'hand');
  const login = middleOf(screen, 'login');
  send('down', [600, 950], finger, 1000);
  send('move', [630, 965], finger, 1020);
  send('cancel', [600, 950], finger, 1040);
  screen.press(screen.getByTestId('board-tool-pen'));
  send('down', [200, 800], pen, 1300);
  send('up', [200, 800], { ...pen, taps: 1 }, 1340);
  await screen.settle();
  isNear(middleOf(screen, 'login'), login);
  source.close();
});

test('a hand, or a call that takes the finger away, leaves no corner in a line made click by click', async () => {
  for (const isPen of [true, false]) {
    const source = await seeded();
    const { screen, send } = await handed(source, 'line');
    const press = (place, how, since) => {
      send('down', place, how, since);
      send('up', place, { ...how, taps: 1 }, since + 40);
    };
    press([200, 800], finger, 1000);
    press([300, 860], finger, 3000);
    send('down', [600, 1000], finger, 5000);
    send('cancel', [600, 1000], finger, 5060);
    press([400, 800], isPen ? pen : finger, isPen ? 5060 : 8000);
    screen.press(screen.getByTestId('board-done'));
    await screen.settle();
    assert.deepEqual(alive(source).at(-1).points, [[0, 0], [100, 60], [200, 0]]);
    source.close();
  }
});

test('a pinch long after a press takes nothing back that was done since', async () => {
  const source = await seeded();
  const { screen, send } = await handed(source, 'line');
  let since = 1000;
  for (const place of [[200, 800], [300, 860], [400, 800]]) {
    send('down', place, finger, since);
    send('up', place, { ...finger, taps: 1 }, since + 40);
    since += 1000;
  }
  const zoom = (by, at) => { for (const [phase, scale] of [['start', 1], ['move', 1.2], ['end', 1]]) screen.pinch(surface(screen), { phase, scale, timeStamp: at, x: 400, y: 600, source: by, ...UPRIGHT }); };
  zoom('trackpad', since);
  screen.press(screen.getByTestId('board-done'));
  await screen.settle();
  assert.equal(alive(source).at(-1).points.length, 3);

  screen.press(screen.getByTestId('board-tool-select'));
  tap(screen, middleOf(screen, 'login'), 1, finger);
  await screen.settle();
  drag(screen, [600, 1000], [600, 960], finger);
  screen.press(screen.getByTestId('board-selection-duplicate'));
  await screen.settle();
  const copy = picked(source);
  assert.notDeepEqual(copy, ['login']);
  zoom('touch', since + 5000);
  await screen.settle();
  assert.deepEqual(picked(source), copy);
  source.close();
});

test('a hand that trembles before the pen comes leaves no mark, and one undo takes back the stroke of the pen', async () => {
  const source = await seeded();
  const { screen, send } = await handed(source, 'pen');
  const count = alive(source).length;
  send('down', [600, 950], finger, 1000);
  for (let i = 1; i <= 12; i++) send('move', [600 + (i % 3), 950 + (i % 2) * 2], finger, 1000 + i * 9);
  send('cancel', [600, 950], finger, 1120);
  send('down', [200, 800], pen, 1120);
  for (let i = 1; i <= 6; i++) send('move', [200 + i * 20, 800], pen, 1120 + i * 9);
  send('up', [320, 800], { ...pen, taps: 0 }, 1200);
  await screen.settle();
  assert.equal(alive(source).length, count + 1);
  assert.ok(alive(source).at(-1).width > 100);
  screen.press(screen.getByTestId('board-undo'));
  await screen.settle();
  assert.equal(alive(source).length, count);
  source.close();
});

test('a hand on another shape does not take the selection from the pen', async () => {
  const source = await seeded();
  const { screen, send } = await handed(source, 'select');
  tap(screen, middleOf(screen, 'login'), 1, pen);
  await screen.settle();
  send('down', middleOf(screen, 'session'), finger, 9000);
  await screen.settle();
  send('cancel', middleOf(screen, 'session'), finger, 9080);
  assert.deepEqual(picked(source), ['login']);
  const { width, height } = byId(drawingOf(source), 'login');
  const [x, y] = middleOf(screen, 'login');
  drag(screen, [x + width / 2 + 4, y + height / 2 + 4], [x + width / 2 + 64, y + height / 2 + 64], { ...pen, timeStamp: 9080 });
  await screen.settle();
  assert.ok(byId(drawingOf(source), 'login').width > width + 20);
  source.close();
});

test('a finger inside an empty shape moves it, but not one that holds others or goes beyond the screen, and a mouse draws a box there', async () => {
  const load = async () => ({ text: fileOf([shape('big', 'rectangle', 0, 0, 380, 300), shape('in', 'rectangle', 40, 40, 60, 50), shape('empty', 'rectangle', 420, 0, 160, 100)]), version: '1' });
  const source = await seeded({ load });
  const screen = await openTablet(source);
  const spot = id => byId(drawingOf(source), id);
  const [x, y] = middleOf(screen, 'empty');
  drag(screen, [x, y], [x + 40, y + 90], finger);
  await screen.settle();
  assert.deepEqual(picked(source), ['empty']);
  assert.ok(spot('empty').y > 50);
  tap(screen, [700, 1000], 1, finger);
  await screen.settle();
  const before = spot('big');
  const [bx, by] = middleOf(screen, 'big');
  drag(screen, [bx, by + 60], [bx, by + 120], finger);
  await screen.settle();
  assert.equal(spot('big').y, before.y);
  isNear(middleOf(screen, 'big'), [bx, by + 60]);
  assert.deepEqual(picked(source), []);
  const was = spot('empty').y;
  const [ex, ey] = middleOf(screen, 'empty');
  drag(screen, [ex - 30, ey - 20], [ex + 30, ey + 20], { ...UPRIGHT });
  await screen.settle();
  assert.equal(spot('empty').y, was);
  source.close();
});

test('a hand that comes to rest right after a stroke of the pen takes nothing back', async () => {
  const source = await seeded();
  const screen = await openTablet(source);
  screen.press(screen.getByTestId('board-tool-pen'));
  await screen.settle();
  const before = alive(source).length;
  const send = (phase, [x, y], timeStamp, by) => screen.pointer(surface(screen), { phase, x, y, timeStamp, ...by });
  send('down', [200, 800], 1000, pen);
  send('move', [260, 830], 1050, pen);
  send('up', [320, 860], 1120, pen);
  await screen.settle();
  const tapTwo = async since => {
    send('down', [420, 920], since, finger);
    send('cancel', [420, 920], since + 30, finger);
    for (const [phase, timeStamp] of [['start', since + 30], ['end', since + 130]]) screen.pinch(surface(screen), { phase, scale: 1, timeStamp, x: 430, y: 925, ...UPRIGHT });
    await screen.settle();
  };
  await tapTwo(1300);
  assert.equal(alive(source).length, before + 1);
  await tapTwo(6000);
  assert.equal(alive(source).length, before, 'later the same tap is meant');
  source.close();
});
