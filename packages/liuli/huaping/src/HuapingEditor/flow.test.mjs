// Drawing and changing a diagram the way people do it all day.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { alive, broad, drag, fileOf, keysOf, middleOf, open, seeded, surface, tap } from '../testing/board.mjs';
import { createHuapingSource } from '../source/source.ts';
import { byId, reader, shape } from '../testing/make.mjs';

const boardWith = async elements => {
  const source = createHuapingSource({ key: 'flow', load: async () => ({ text: fileOf(elements), version: '1' }) });
  await source.open();
  return source;
};
const words = screen => screen.queryAll(({ testId }) => testId === 'board-text')[0];
const picked = source => source.getState().selectedIds;

test('Tab goes along a diagram, takes its words along while they are typed, and adds a shape only at the end', async () => {
  const source = await seeded();
  const screen = await open(source, broad);
  const keys = keysOf(screen);
  tap(screen, middleOf(screen, 'login'));
  await screen.settle();
  const count = alive(source).length;
  keys.press('Tab');
  await screen.settle();
  assert.deepEqual(picked(source), ['session']);
  assert.equal(alive(source).length, count);
  assert.equal(words(screen), undefined);
  keys.press('Shift+Tab');
  await screen.settle();
  keys.press('Enter');
  screen.type(words(screen), 'Sign in');
  screen.key(words(screen), 'Tab');
  await screen.settle();
  assert.equal(words(screen).props.inputValue, 'Session', 'the words of the next one are open');
  screen.key(words(screen), 'Tab');
  await screen.settle();
  assert.equal(alive(source).length, count + 2, 'a shape and its arrow');
  source.close();
});

test('words of a shape already selected open with one press, all of them selected for a mouse', async () => {
  const source = await seeded();
  const screen = await open(source, broad);
  tap(screen, middleOf(screen, 'login'));
  await screen.settle();
  assert.equal(words(screen), undefined);
  tap(screen, middleOf(screen, 'login'));
  await screen.settle();
  assert.equal(words(screen).props.inputValue, 'Login');
  source.close();
});

test('the name of a frame picks it, and opens to be changed', async () => {
  const source = await boardWith([{ ...shape('steps', 'frame', 0, 0, 300, 200), name: 'Steps' }]);
  const screen = await open(source, broad);
  const [x, y] = middleOf(screen, 'steps');
  const name = [x - 140, y - 100 - 12];
  tap(screen, name);
  await screen.settle();
  assert.deepEqual(picked(source), ['steps']);
  tap(screen, name, 2);
  await screen.settle();
  assert.equal(words(screen).props.inputValue, 'Steps');
  source.close();
});

test('with Command a press picks one of a group, and a drag draws a box over a filled shape', async () => {
  const source = await boardWith([
    { ...shape('back', 'rectangle', 0, 0, 500, 300), backgroundColor: '#a5d8ff' },
    { ...shape('a', 'rectangle', 50, 50, 80, 60), backgroundColor: '#ffffff', groupIds: ['g'] },
    { ...shape('b', 'rectangle', 200, 50, 80, 60), backgroundColor: '#ffffff', groupIds: ['g'] },
  ]);
  const screen = await open(source, broad);
  tap(screen, middleOf(screen, 'a'), 1, { metaKey: true });
  await screen.settle();
  assert.deepEqual(picked(source), ['a']);
  const [x, y] = middleOf(screen, 'back');
  tap(screen, [x, y + 250]);
  drag(screen, [x - 230, y - 130], [x + 60, y + 60], { metaKey: true });
  await screen.settle();
  assert.deepEqual([...picked(source)].sort(), ['a', 'b']);
  assert.equal(byId(source.getState().drawing, 'back').x, 0);
  source.close();
});

test('a text dragged out breaks its lines at that width', async () => {
  const source = await seeded();
  const screen = await open(source, broad);
  screen.press(screen.getByTestId('board-tool-text'));
  drag(screen, [400, 500], [600, 560]);
  await screen.settle();
  screen.type(words(screen), 'Everybody who signs in gets a session that ends after a day');
  screen.key(words(screen), 'Escape');
  await screen.settle();
  const made = alive(source).at(-1);
  assert.deepEqual([made.autoResize, Math.round(made.width)], [false, 200]);
  assert.ok(made.text.includes('\n') && !made.originalText.includes('\n'));
  source.close();
});

test('an undo selects what it brings back', async () => {
  const source = await seeded();
  const screen = await open(source, broad);
  tap(screen, middleOf(screen, 'login'));
  await screen.settle();
  keysOf(screen).press('Backspace');
  await screen.settle();
  assert.deepEqual(picked(source), []);
  screen.press(screen.getByTestId('board-undo'));
  await screen.settle();
  assert.deepEqual(picked(source), ['login']);
  source.close();
});

test('on a phone a finger moves the paper from a shape not picked, and the shape once it is', async () => {
  const source = await seeded();
  const screen = await open(source, { sizeClass: 'compact', pointer: 'coarse', viewport: { width: 390, height: 700 } });
  const touch = (from, by) => {
    const send = (phase, [x, y], more = {}) => screen.pointer(surface(screen), { phase, x, y, pointerType: 'touch', width: 390, height: 700, ...more });
    send('down', from);
    for (const share of [0.5, 1]) send('move', [from[0] + by[0] * share, from[1] + by[1] * share]);
    send('up', [from[0] + by[0], from[1] + by[1]], { taps: 0 });
  };
  const was = byId(source.getState().drawing, 'login').y;
  const from = middleOf(screen, 'login');
  touch([from[0] - 30, from[1]], [0, 80]);
  await screen.settle();
  assert.equal(byId(source.getState().drawing, 'login').y, was);
  const moved = middleOf(screen, 'login');
  assert.ok(Math.abs(moved[1] - from[1] - 80) < 2);
  tap(screen, [moved[0] - 30, moved[1]], 1, { pointerType: 'touch' });
  await screen.settle();
  touch([moved[0] - 30, moved[1]], [0, 80]);
  await screen.settle();
  assert.notEqual(byId(source.getState().drawing, 'login').y, was);
  source.close();
});

test('on a phone a finger picks several, by taps and by a box, until it is done', async () => {
  const source = await seeded();
  source.apply([{ op: 'add', elements: [shape('third', 'rectangle', 0, 400, 180, 80), shape('fourth', 'rectangle', 400, 400, 180, 80)].map(element => ({ ...element, backgroundColor: '#a5d8ff' })) }]);
  const screen = await open(source, { sizeClass: 'compact', pointer: 'coarse', viewport: { width: 390, height: 700 } });
  const touch = { pointerType: 'touch', width: 390, height: 700 };
  const tapOn = async id => { const [x, y] = middleOf(screen, id); tap(screen, [x - 12, y], 1, touch); await screen.settle(); };
  const picked = () => [...source.getState().selectedIds].sort();
  await tapOn('login');
  assert.deepEqual(picked(), ['login']);
  screen.press(screen.getByTestId('board-selection-several'));
  await tapOn('third');
  await tapOn('session');
  assert.deepEqual(picked(), ['login', 'session', 'third']);
  await tapOn('login');
  assert.deepEqual(picked(), ['session', 'third'], 'a second tap takes it out');
  const [x, y] = middleOf(screen, 'fourth');
  const reach = (middleOf(screen, 'fourth')[0] - middleOf(screen, 'third')[0]) / 4 + 6;
  drag(screen, [x + reach, y + reach], [x - reach, y - reach], touch);
  await screen.settle();
  assert.deepEqual(picked(), ['fourth', 'session', 'third'], 'a box adds, and the paper stays');
  assert.deepEqual(middleOf(screen, 'fourth'), [x, y]);
  screen.press(screen.getByTestId('board-login'));
  await screen.settle();
  assert.deepEqual(picked(), ['fourth', 'login', 'session', 'third'], 'so does a press on its name');
  screen.press(screen.getByTestId('board-login'));
  await screen.settle();
  const [left, top] = middleOf(screen, 'login');
  screen.pointer(surface(screen), { phase: 'down', x: left - 12, y: top, ...touch });
  screen.fire(surface(screen).parent, 'onContextMenu', JSON.stringify({ pageX: left - 12, pageY: top, pointer: 'touch' }));
  await screen.settle();
  assert.deepEqual(picked(), ['fourth', 'login', 'session', 'third'], 'and a long one, with its menu');
  screen.escape();
  await screen.settle();
  screen.press(screen.getByTestId('board-selection-several'));
  await tapOn('login');
  assert.deepEqual(picked(), ['login'], 'as before again');
  source.close();
});

test('going through a suggestion, a press on a change goes to it', async () => {
  const source = await seeded();
  const screen = await open(source, broad);
  reader(source, { id: 'a1', label: 'Lingxi' }).apply(['login', 'session'].map(id => ({ op: 'update', id, set: { backgroundColor: '#ffc9c9' } })));
  await screen.settle();
  screen.press(screen.getByTestId('board-review-each'));
  assert.ok(screen.getByText('Change 1 of 2'));
  tap(screen, middleOf(screen, 'session'));
  await screen.settle();
  assert.ok(screen.getByText('Change 2 of 2'));
  assert.deepEqual(picked(source), []);
  source.close();
});

test('on a phone what is styled comes out from under the panel', async () => {
  const source = await seeded();
  source.apply([{ op: 'add', elements: [{ ...shape('low', 'rectangle', 0, 700, 180, 80), backgroundColor: '#a5d8ff' }] }]);
  const screen = await open(source, { sizeClass: 'compact', pointer: 'coarse', viewport: { width: 390, height: 700 } });
  const [x, y] = middleOf(screen, 'low');
  tap(screen, [x - 12, y], 1, { pointerType: 'touch', width: 390, height: 700 });
  await screen.settle();
  screen.press(screen.getByTestId('board-style'));
  await screen.settle();
  const [, after] = middleOf(screen, 'low');
  assert.ok(y > 350 && after < 350 && after > 60, `${y} to ${after}`);
  source.close();
});
