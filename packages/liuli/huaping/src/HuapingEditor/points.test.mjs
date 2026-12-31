// Several points of one line, picked, moved and taken out on the board, and things gone around with a finger.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { newLinear } from '../edit/create.ts';
import { drawn } from '../testing/harness.mjs';
import { byId, shape } from '../testing/make.mjs';
import { alive, at, drag, fileOf, keysOf, middleOf, open, seeded, surface, tap, wide } from '../testing/board.mjs';

const POINTS = [[0, 0], [150, 120], [300, 0], [450, 120]];
const line = (id = 'line', points = POINTS, more = {}) => ({ ...newLinear('line', points), id, seed: 7, roundness: null, ...more });
const drawingOf = source => source.getState().drawing;
const lineOf = source => byId(drawingOf(source), 'line');
const placesOf = ({ x, y, points }) => points.map(([dx, dy]) => [Math.round(x + dx), Math.round(y + dy)]);
const picked = source => [...source.getState().selectedIds].sort();
const SHIFT = { shiftKey: true };

/** A board with a line on it that is selected, between two shapes that say where things are on screen. */
async function lined(elements = [line()], env = wide, hand = {}) {
  const marks = [shape('zero', 'rectangle', -120, -120, 40, 40), shape('far', 'rectangle', 540, 200, 40, 40)];
  const source = await seeded({ load: async () => ({ text: fileOf([...marks, ...elements]), version: '1' }) });
  const screen = await open(source, env);
  /** A place of the drawing on screen. */
  const spot = ([x, y]) => {
    const [[ax, ay], [bx, by]] = [middleOf(screen, 'zero'), middleOf(screen, 'far')];
    return [ax + ((x + 100) * (bx - ax)) / 660, ay + ((y + 100) * (by - ay)) / 320];
  };
  tap(screen, spot([75, 60]), 1, hand);
  await screen.settle();
  assert.deepEqual(picked(source), ['line']);
  const pick = async (...places) => {
    for (const place of places) {
      tap(screen, spot(place), 1, { ...SHIFT, ...hand });
      await screen.settle();
    }
  };
  const pull = async (from, to, more = {}) => {
    drag(screen, spot(from), spot(to), { ...hand, ctrlKey: true, metaKey: true, ...more });
    await screen.settle();
  };
  return { source, screen, spot, pick, pull };
}
const isNear = (points, wanted) => {
  assert.equal(points.length, wanted.length, JSON.stringify(points));
  points.forEach(([x, y], i) => assert.ok(Math.hypot(x - wanted[i][0], y - wanted[i][1]) <= 3, `${JSON.stringify(points)} is not ${JSON.stringify(wanted)}`));
};

test('points picked with Shift are dragged together, in one step to undo, and stay picked', async () => {
  const { source, screen, pick, pull } = await lined();
  const keys = keysOf(screen);
  await pick([150, 120], [450, 120]);
  assert.deepEqual([placesOf(lineOf(source)), source.getState().canUndo, picked(source)], [POINTS, false, ['line']]);
  await pull([150, 120], [180, 200]);
  isNear(placesOf(lineOf(source)), [[0, 0], [180, 200], [300, 0], [480, 200]]);
  await pull([480, 200], [450, 160]);
  isNear(placesOf(lineOf(source)), [[0, 0], [150, 160], [300, 0], [450, 160]]);
  keys.undo();
  await screen.settle();
  isNear(placesOf(lineOf(source)), [[0, 0], [180, 200], [300, 0], [480, 200]]);
  keys.undo();
  await screen.settle();
  assert.deepEqual([placesOf(lineOf(source)), source.getState().canUndo], [POINTS, false]);
  source.close();
});

test('picked points look different until they are let go', async () => {
  const { source, screen, pick } = await lined();
  // A role of the theme, so that it is right in the dark as well.
  const isMarked = () => drawn(screen).some(({ styles }) => [...styles].includes('accent/30'));
  assert.ok(!isMarked());
  await pick([150, 120]);
  assert.ok(isMarked());
  await pick([150, 120]);
  assert.ok(!isMarked());
  source.close();
});

test('a point that is not picked is dragged alone, and the others are no longer picked then', async () => {
  const { source, pick, pull } = await lined();
  await pick([150, 120], [450, 120]);
  await pull([300, 0], [300, -60]);
  isNear(placesOf(lineOf(source)), [[0, 0], [150, 120], [300, -60], [450, 120]]);
  await pull([150, 120], [150, 180]);
  isNear(placesOf(lineOf(source)), [[0, 0], [150, 180], [300, -60], [450, 120]]);
  source.close();
});

test('Delete takes the picked points while two are left, and else the line', async () => {
  const { source, screen, pick } = await lined();
  const keys = keysOf(screen);
  await pick([150, 120], [300, 0]);
  keys.press('Backspace');
  await screen.settle();
  isNear(placesOf(lineOf(source)), [[0, 0], [450, 120]]);
  assert.deepEqual(picked(source), ['line']);
  keys.undo();
  await screen.settle();
  assert.deepEqual(placesOf(lineOf(source)), POINTS);
  await pick([0, 0], [150, 120], [300, 0]);
  keys.press('Backspace');
  await screen.settle();
  assert.deepEqual(alive(source).map(({ id }) => id).sort(), ['far', 'zero']);
  source.close();
});

test('Escape cancels a drag, then lets go of the points, then of the line', async () => {
  const { source, screen, spot, pick, pull } = await lined();
  const keys = keysOf(screen);
  await pick([150, 120], [450, 120]);
  const send = (phase, place) => screen.pointer(surface(screen), { phase, ...Object.fromEntries(spot(place).map((value, i) => ['xy'[i], value])), pointerType: 'mouse', ...at });
  send('down', [150, 120]);
  send('move', [200, 200]);
  keys.press('Escape');
  send('up', [200, 200]);
  await screen.settle();
  assert.deepEqual(placesOf(lineOf(source)), POINTS);
  await pull([150, 120], [150, 160]);
  isNear(placesOf(lineOf(source)), [[0, 0], [150, 160], [300, 0], [450, 160]]);
  keys.press('Escape');
  assert.deepEqual(picked(source), ['line']);
  await pull([150, 160], [150, 120]);
  isNear(placesOf(lineOf(source)), [[0, 0], [150, 120], [300, 0], [450, 160]]);
  keys.press('Escape');
  await screen.settle();
  assert.deepEqual(picked(source), []);
  source.close();
});

test('the points are let go with the selection, with another tool, and when the line gets more or fewer', async () => {
  const { source, screen, spot, pick, pull } = await lined();
  const keys = keysOf(screen);
  const alone = async () => {
    await pull([150, 120], [150, 170]);
    isNear(placesOf(lineOf(source)).slice(-1), [[450, 120]]);
    keys.undo();
    await screen.settle();
  };
  await pick([150, 120], [450, 120]);
  tap(screen, middleOf(screen, 'far').map(value => value + 20));
  await screen.settle();
  tap(screen, spot([75, 60]));
  await screen.settle();
  await alone();
  await pick([150, 120], [450, 120]);
  keys.letter('h');
  keys.letter('v');
  await screen.settle();
  assert.deepEqual(picked(source), ['line']);
  await alone();
  await pick([150, 120], [450, 120]);
  const { id: _, ...longer } = line('other', [...POINTS.slice(0, 3), [380, 60], POINTS[3]]);
  source.apply([{ op: 'update', id: 'line', set: { points: longer.points } }]);
  await screen.settle();
  source.apply([{ op: 'update', id: 'line', set: { points: line().points } }]);
  await screen.settle();
  await alone();
  source.close();
});

test('a press that the system takes away, or a pinch, picks no point', async () => {
  const { source, screen, spot } = await lined();
  const [x, y] = spot([150, 120]);
  const press = phase => screen.pointer(surface(screen), { phase, x, y, pointerType: 'mouse', ...at, ...SHIFT });
  press('down');
  press('cancel');
  await screen.settle();
  press('down');
  for (const phase of ['start', 'end']) screen.pinch(surface(screen), { phase, x, y, source: 'touch', ...at });
  await screen.settle();
  keysOf(screen).press('Backspace');
  await screen.settle();
  assert.equal(lineOf(source)?.isDeleted ?? true, true, 'no point was picked: the line goes');
  source.close();
});

const PHONE = { width: 390, height: 700 };
const finger = { pointerType: 'touch', ...PHONE };

test('Delete in the middle of a drag takes the picked points for good', async () => {
  const { source, screen, spot, pick } = await lined();
  await pick([150, 120], [450, 120]);
  const send = (phase, place, more = {}) => { const [x, y] = spot(place); screen.pointer(surface(screen), { phase, x, y, pointerType: 'mouse', ...at, ...more }); };
  send('down', [150, 120]);
  send('move', [150, 200]);
  keysOf(screen).press('Backspace');
  await screen.settle();
  send('move', [150, 240]);
  send('up', [150, 240], { taps: 0 });
  await screen.settle();
  isNear(placesOf(lineOf(source)), [[0, 0], [300, 0]]);
  source.close();
});

test('a press that misses the next point leaves the picked ones: Delete takes them, not the line', async () => {
  const phone = { sizeClass: 'compact', pointer: 'coarse', viewport: { width: at.width, height: at.height } };
  for (const isPhone of [false, true]) {
    const { source, screen, spot, pick } = await lined([line()], isPhone ? phone : wide, isPhone ? { pointerType: 'touch' } : {});
    if (isPhone) {
      screen.press(screen.getByTestId('board-selection-several'));
      await screen.settle();
    }
    await pick([150, 120], [300, 0], [470, 220]);
    assert.deepEqual(picked(source), ['line']);
    if (isPhone) screen.press(screen.getByTestId('board-selection-delete'));
    else keysOf(screen).press('Backspace');
    await screen.settle();
    isNear(placesOf(lineOf(source)), [[0, 0], [450, 120]]);
    source.close();
  }
});

test('no key takes away a stroke that is being drawn', async () => {
  const source = await seeded();
  const screen = await open(source, wide);
  const keys = keysOf(screen);
  keys.letter('p');
  const count = alive(source).length;
  const send = (phase, [x, y], more = {}) => screen.pointer(surface(screen), { phase, x, y, pointerType: 'mouse', ...at, ...more });
  send('down', [200, 500]);
  for (let i = 1; i < 30; i++) {
    send('move', [200 + i * 8, 500 + (i % 5) * 6]);
    if (i === 15) for (const key of ['Backspace', 'Delete']) keys.press(key);
  }
  send('up', [432, 500], { taps: 0 });
  await screen.settle();
  assert.equal(alive(source).length, count + 1);
  assert.ok(alive(source).at(-1).width > 200);
  source.close();
});

test('a press on the line itself lets go of its points: Delete takes the line then', async () => {
  const { source, screen, spot, pick } = await lined();
  await pick([150, 120], [450, 120]);
  tap(screen, spot([75, 60]));
  await screen.settle();
  keysOf(screen).press('Delete');
  await screen.settle();
  assert.equal(alive(source).length, 2);
  source.close();
});

test('points can be picked when what was selected with the line is gone', async () => {
  const { source, screen, spot, pick } = await lined();
  tap(screen, middleOf(screen, 'zero').map((value, i) => value - (i ? 0 : 20 * (spot([1, 0])[0] - spot([0, 0])[0]))), 1);
  await screen.settle();
  assert.deepEqual(picked(source), ['zero']);
  tap(screen, spot([75, 60]), 1, SHIFT);
  await screen.settle();
  assert.deepEqual(picked(source), ['line', 'zero']);
  const corner = spot([150, 120]);
  source.apply([{ op: 'delete', ids: ['zero'] }]);
  await screen.settle();
  tap(screen, corner, 1, SHIFT);
  await screen.settle();
  keysOf(screen).press('Delete');
  await screen.settle();
  isNear(placesOf(lineOf(source)), [[0, 0], [300, 0], [450, 120]]);
  source.close();
});

test('on a phone taps pick points while several are picked, and a drag moves them together', async () => {
  const { source, screen, spot } = await lined([line()], { sizeClass: 'compact', pointer: 'coarse', viewport: PHONE }, finger);
  screen.press(screen.getByTestId('board-selection-several'));
  await screen.settle();
  for (const place of [[150, 120], [450, 120]]) {
    tap(screen, spot(place), 1, finger);
    await screen.settle();
  }
  assert.deepEqual([picked(source), placesOf(lineOf(source))], [['line'], POINTS]);
  drag(screen, spot([150, 120]), spot([150, 40]), { ...finger, metaKey: true, ctrlKey: true });
  await screen.settle();
  const [, [, a], , [, b]] = placesOf(lineOf(source));
  assert.ok(a < 70 && b < 70 && Math.abs(a - b) <= 1, `${a}, ${b}`);
  screen.press(screen.getByTestId('board-selection-delete'));
  await screen.settle();
  isNear(placesOf(lineOf(source)), [[0, 0], [300, 0]]);
  source.close();
});

test('on a phone a finger goes around several while it picks several, and else moves the paper', async () => {
  const box = (id, x, y) => shape(id, 'rectangle', x, y, 100, 60, { backgroundColor: '#a5d8ff' });
  const source = await seeded({ load: async () => ({ text: fileOf([box('a', 0, 0), box('b', 160, 0), box('c', 0, 300), box('d', 200, 300)]), version: '1' }) });
  const screen = await open(source, { sizeClass: 'compact', pointer: 'coarse', viewport: PHONE });
  const go = async () => {
    const [[ax, ay], [bx]] = [middleOf(screen, 'a'), middleOf(screen, 'b')];
    const unit = (bx - ax) / 160;
    const way = [[-90, 60], [-90, -60], [80, -70], [250, -60], [250, 60], [80, 70], [-80, 65]].map(([x, y]) => [ax + x * unit, ay + y * unit]);
    screen.pointer(surface(screen), { phase: 'down', x: way[0][0], y: way[0][1], ...finger });
    for (const [x, y] of way.slice(1)) screen.pointer(surface(screen), { phase: 'move', x, y, ...finger });
    const [x, y] = way.at(-1);
    screen.pointer(surface(screen), { phase: 'up', x, y, taps: 0, ...finger });
    await screen.settle();
  };
  tap(screen, middleOf(screen, 'c'), 1, finger);
  await screen.settle();
  screen.press(screen.getByTestId('board-selection-several'));
  await screen.settle();
  const where = middleOf(screen, 'a');
  await go();
  assert.deepEqual(picked(source), ['a', 'b', 'c']);
  assert.deepEqual(middleOf(screen, 'a'), where, 'the paper stays');
  screen.press(screen.getByTestId('board-selection-several'));
  await screen.settle();
  await go();
  assert.notDeepEqual(middleOf(screen, 'a'), where);
  assert.deepEqual(picked(source), ['a', 'b', 'c']);
  source.close();
});
