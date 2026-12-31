// What things are drawn with, chosen on the panel, and kept for the next board.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { alive, broad, device, drag, fileOf, fromMenu, keysOf, middleOf, one, open, seeded, surface, tap } from '../testing/board.mjs';
import { PEN_WIDTHS } from '../schema/defaults.ts';
import { byId, shape } from '../testing/make.mjs';
import { DEFAULT_STYLE, newStroke } from '../edit/create.ts';
import { boundsOf } from '../geometry/box.ts';

const drawingOf = source => source.getState().drawing;
const there = (screen, id) => screen.queryAll(node => node.testId === id).length > 0;
const click = async (screen, id) => {
  screen.press(screen.getByTestId(id));
  await screen.settle();
};
const choose = async (screen, group, name) => {
  const hit = screen.queryAll(node => node.props.ariaLabel === group).flatMap(function all(node) { return [node, ...(node.children ?? []).flatMap(all)]; }).find(({ props }) => props?.ariaLabel === name);
  assert.ok(hit, `${group}: ${name}`);
  screen.press(hit);
  await screen.settle();
};
const more = async screen => {
  if (!screen.getByTestId('board-style-panel-more').props.ariaExpanded) await click(screen, 'board-style-panel-more');
};
const clicks = async (screen, points) => {
  for (const point of points) {
    tap(screen, point);
    await screen.settle();
  }
};
const blank = (options = {}) => seeded({ load: async () => ({ text: fileOf([]), version: '1' }), ...options });

test('a line made click by click has sharp corners, closes to a shape that is filled, and can be made round', async () => {
  const source = await blank();
  const screen = await open(source, broad);
  await click(screen, 'board-tool-line');
  await clicks(screen, [[500, 200], [700, 200], [700, 400], [500, 200]]);
  const line = () => alive(source)[0];
  assert.deepEqual([line().roundness, line().polygon], [null, true]);
  await click(screen, 'board-style-panel-fill-sky');
  assert.equal(line().backgroundColor, '#a5d8ff');
  await more(screen);
  await choose(screen, 'Corners', 'Round');
  assert.ok(line().roundness);
  await click(screen, 'board-tool-rectangle');
  drag(screen, [500, 450], [600, 520]);
  await screen.settle();
  assert.ok(alive(source)[1].roundness, 'the corners of shapes stay as they were');
  source.close();
});

test('an open line is not offered a fill, and a picture its corners and how much shows through', async () => {
  const picture = { ...shape('p', 'rectangle', 200, 0, 120, 80), type: 'image', fileId: null, status: 'saved', scale: [1, 1], crop: null, roundness: null };
  const line = { ...shape('l', 'rectangle', 0, 0, 100, 60), type: 'line', points: [[0, 0], [100, 60]], roundness: null, startBinding: null, endBinding: null, startArrowhead: null, endArrowhead: null };
  const source = await seeded({ load: async () => ({ text: fileOf([line, picture]), version: '1' }) });
  const screen = await open(source, broad);
  tap(screen, middleOf(screen, 'l'));
  await screen.settle();
  assert.ok(there(screen, 'board-style-panel') && !there(screen, 'board-style-panel-fill-sky'));
  tap(screen, middleOf(screen, 'p'));
  await screen.settle();
  assert.ok(!there(screen, 'board-style-panel-stroke-red'));
  if (there(screen, 'board-style-panel-more')) await more(screen);
  await choose(screen, 'Corners', 'Round');
  assert.ok(byId(drawingOf(source), 'p').roundness);
  assert.ok(there(screen, 'board-style-panel-opacity'));
  source.close();
});

test('what was drawn with last is there on the next board and after the app was closed, and only that', async () => {
  const storage = device();
  const first = await blank({ storage });
  const screen = await open(first, broad);
  await click(screen, 'board-tool-rectangle');
  await click(screen, 'board-style-panel-stroke-red');
  await click(screen, 'board-tool-keep');
  await click(screen, 'board-tool-pen');
  await choose(screen, 'Line width', 'Extra bold');
  await first.close();
  const { style, keepsTool } = storage.kept.get('huaping:hand');
  assert.deepEqual([style, keepsTool], [{ strokeColor: '#e03131' }, true]);
  // Another storage object with the same content is the app started again.
  for (const next of [storage, Object.assign(device(), { get: storage.get })]) {
    const source = await blank({ key: 'other', storage: next });
    const board = await open(source, broad);
    assert.equal(board.getByTestId('board-tool-keep').props.ariaPressed, 1);
    await click(board, 'board-tool-ellipse');
    drag(board, [500, 300], [600, 380]);
    await board.settle();
    await click(board, 'board-tool-pen');
    drag(board, [500, 450], [640, 480]);
    await board.settle();
    const [ellipse, stroke] = alive(source);
    assert.deepEqual([ellipse.strokeColor, ellipse.strokeWidth, stroke.strokeColor], ['#e03131', 2, '#e03131']);
    assert.equal(stroke.strokeWidth, PEN_WIDTHS[2]);
    source.close();
  }
});

test('what is kept and cannot be drawn with is left out, and what is chosen before it comes stays', async () => {
  let give;
  const storage = { ...device(), get: async key => (key === 'huaping:hand' ? new Promise(resolve => (give = resolve)) : null) };
  const source = await blank({ storage });
  const screen = await open(source, broad);
  await click(screen, 'board-tool-rectangle');
  give({ style: { strokeColor: 'url(x)', opacity: 'much', backgroundColor: '#ffc9c9', unknown: 1 }, penWidth: -4 });
  await screen.settle();
  await screen.settle();
  drag(screen, [500, 300], [600, 380]);
  await screen.settle();
  const [made] = alive(source);
  assert.deepEqual([made.strokeColor, made.opacity, made.backgroundColor], ['#1e1e1e', 100, '#ffc9c9']);
  source.close();
});

test('the way back shows only while nothing of the drawing is in sight', async () => {
  const source = await seeded();
  const screen = await open(source, broad);
  assert.ok(!there(screen, 'board-back'));
  screen.wheel(surface(screen), { x: 600, y: 300, width: 1280, height: 700, deltaX: 4000, deltaY: 0 });
  await screen.settle();
  await click(screen, 'board-back');
  assert.ok(!there(screen, 'board-back'));
  const [x] = middleOf(screen, 'login');
  assert.ok(x > 0 && x < 1280);
  source.close();
});

test('an arrow takes the ends of a diagram of data', async () => {
  const source = await seeded();
  const screen = await open(source, broad);
  tap(screen, middleOf(screen, 'arrow'));
  await screen.settle();
  await click(screen, 'board-style-panel-endHead');
  screen.press(one(screen, 'For data diagrams'));
  await screen.settle();
  await click(screen, 'board-style-panel-endHead-cardinality_many');
  assert.equal(byId(drawingOf(source), 'arrow').endArrowhead, 'cardinality_many');
  source.close();
});

test('words in a shape without an outline are visible while typing and after', async () => {
  const box = shape('box', 'rectangle', 0, 0, 180, 80, { strokeColor: 'transparent', backgroundColor: '#ffc9c9' });
  const source = await seeded({ load: async () => ({ text: fileOf([box]), version: '1' }) });
  const screen = await open(source, broad);
  tap(screen, middleOf(screen, 'box'), 2);
  await screen.settle();
  const field = screen.getByTestId('board-text');
  assert.equal(field.props.color, '#1e1e1e');
  screen.type(field, 'Ready');
  screen.key(screen.getByTestId('board-text'), 'Escape');
  await screen.settle();
  assert.equal(alive(source).find(each => each.originalText === 'Ready').strokeColor, '#1e1e1e');
  source.close();
});

test('words are readable on a dark fill by themselves, and take a color of their own, also while they are typed', async () => {
  const source = await seeded();
  const screen = await open(source, broad);
  const words = id => byId(drawingOf(source), id).strokeColor;
  tap(screen, middleOf(screen, 'login'), 2);
  await screen.settle();
  await click(screen, 'board-style-panel-text-red');
  assert.equal(screen.getByTestId('board-text').props.color, '#e03131');
  screen.key(screen.getByTestId('board-text'), 'Escape');
  await screen.settle();
  assert.deepEqual([words('login-text'), words('login'), words('session-text')], ['#e03131', '#1e1e1e', '#1e1e1e']);
  await click(screen, 'board-style-panel-stroke-green');
  assert.deepEqual([words('login-text'), words('login')], ['#e03131', '#2f9e44']);
  source.close();
});

test('a standalone text can change its color while being typed over a default text color', async () => {
  const source = await blank();
  const screen = await open(source, broad, {}, 'defaultStyle={{ textColor: "#123456" }}');
  await click(screen, 'board-tool-text');
  await clicks(screen, [[500, 200]]);
  assert.equal(screen.getByTestId('board-text').props.color, '#123456');
  await click(screen, 'board-style-panel-text-red');
  screen.type(screen.getByTestId('board-text'), 'Ready');
  screen.key(screen.getByTestId('board-text'), 'Escape');
  await screen.settle();
  assert.equal(alive(source)[0].strokeColor, '#e03131');
  source.close();
});

test('a color chosen for the words of one shape does not color those of the next', async () => {
  const source = await blank();
  const screen = await open(source, broad);
  const words = async (from, to, text, color) => {
    await click(screen, 'board-tool-rectangle');
    await drag(screen, from, to);
    await click(screen, 'board-selection-text');
    if (color) await click(screen, `board-style-panel-text-${color}`);
    screen.type(screen.getByTestId('board-text'), text);
    screen.key(screen.getByTestId('board-text'), 'Escape');
    await screen.settle();
    return alive(source).find(each => each.type === 'text' && each.text === text).strokeColor;
  };
  assert.equal(await words([300, 200], [420, 280], 'One', 'red'), '#e03131');
  assert.equal(await words([500, 200], [620, 280], 'Two'), '#1e1e1e');
  source.close();
});

test('a color is taken from the drawing by one press, for what is picked and what is drawn next; nothing else is picked by it', async () => {
  const elements = [shape('a', 'rectangle', 0, 0, 120, 80, { strokeColor: '#1e1e1e' }), shape('b', 'rectangle', 200, 0, 120, 80, { strokeColor: '#123456', backgroundColor: '#fedcba' })];
  const source = await seeded({ load: async () => ({ text: fileOf(elements), version: '1' }) });
  const screen = await open(source, broad);
  const find = id => byId(drawingOf(source), id);
  const [ax, ay] = middleOf(screen, 'a');
  const [bx, by] = middleOf(screen, 'b');
  tap(screen, [ax - 60, ay]);
  await screen.settle();
  const has = id => there(screen, id);
  await click(screen, 'board-style-panel-fill-more');
  await click(screen, 'board-style-panel-fill-take');
  assert.equal(has('board-style-panel'), false, 'the panel leaves the drawing free');
  tap(screen, [bx, by]);
  await screen.settle();
  assert.equal(find('a').backgroundColor, '#fedcba');
  assert.deepEqual([source.getState().selectedIds, has('board-style-panel')], [['a'], true]);
  keysOf(screen).letter('i');
  await screen.settle();
  drag(screen, [bx - 60, by], [bx - 60, by + 60]);
  await screen.settle();
  assert.equal(find('b').x, 200, 'a drag takes nothing and moves nothing');
  tap(screen, [bx - 60, by]);
  await screen.settle();
  assert.equal(find('a').strokeColor, '#123456');
  source.undo();
  assert.deepEqual([find('a').strokeColor, find('a').backgroundColor], ['#1e1e1e', '#fedcba'], 'each is a step');
  keysOf(screen).letter('i');
  await screen.settle();
  keysOf(screen).press('Escape');
  await screen.settle();
  assert.deepEqual([source.getState().selectedIds, has('board-style-panel')], [['a'], true], 'Escape only puts it away');
  source.close();
});

test('the style brush gives a look to all that is pressed, one step each, until it is put away', async () => {
  const source = await seeded({ load: async () => ({ version: '1', text: fileOf([
    shape('from', 'rectangle', 0, 0, 120, 70, { strokeColor: '#e03131', backgroundColor: '#ffc9c9', strokeWidth: 4, roundness: null }),
    shape('to', 'ellipse', 200, 0, 120, 70), { ...shape('kept', 'diamond', 400, 0, 120, 70, { backgroundColor: '#b2f2bb' }), locked: true },
    shape('line', 'rectangle', 0, 160, 200, 60),
  ]) }) });
  const screen = await open(source, broad);
  const press = async at => { tap(screen, at); await screen.settle(); };
  await press(middleOf(screen, 'from'));
  await click(screen, 'board-selection-brush');
  assert.ok(!there(screen, 'board-selection'), 'nothing covers what is pressed next');
  for (const id of ['to', 'line', 'kept']) await press(middleOf(screen, id));
  const look = id => (({ strokeColor, backgroundColor, strokeWidth }) => [strokeColor, backgroundColor, strokeWidth])(byId(drawingOf(source), id));
  assert.deepEqual(look('to'), ['#e03131', '#ffc9c9', 4]);
  assert.deepEqual([look('line')[0], look('line')[2]], ['#e03131', 4]);
  assert.notEqual(look('kept')[0], '#e03131');
  screen.press(screen.getByTestId('board-undo'));
  await screen.settle();
  assert.notEqual(look('line')[0], '#e03131');
  assert.equal(look('to')[0], '#e03131', 'each press is a step of its own');
  const [x, y] = middleOf(screen, 'line');
  await press([x, y + 150]);
  await press(middleOf(screen, 'line'));
  assert.ok(there(screen, 'board-selection'), 'put away, a press selects again');
  source.close();
});

test('a size and an angle are typed: a shape keeps its corner, a turned one its middle, words stay inside', async () => {
  const source = await seeded({ load: async () => ({ version: '1', text: fileOf([shape('a', 'rectangle', 40, 30, 120, 70)]) }) });
  const screen = await open(source, broad);
  const typed = async (name, value) => {
    const field = () => screen.getByTestId(`board-style-panel-${name}`);
    screen.type(field(), value);
    screen.submit(field());
    await screen.settle();
  };
  const now = () => byId(drawingOf(source), 'a');
  tap(screen, [middleOf(screen, 'a')[0], middleOf(screen, 'a')[1]]);
  await screen.settle();
  await more(screen);
  await typed('width', '200');
  await typed('height', '99,5');
  assert.deepEqual([now().x, now().y, now().width, now().height], [40, 30, 200, 99.5]);
  for (const wrong of ['', 'wide', '0', '-5']) await typed('width', wrong);
  assert.equal(now().width, 200);
  await typed('angle', '-90');
  assert.ok(Math.abs(now().angle - (3 * Math.PI) / 2) < 1e-9);
  await typed('width', '100');
  assert.deepEqual([now().x + now().width / 2, now().y + now().height / 2], [140, 79.75]);
  screen.press(screen.getByTestId('board-undo'));
  await screen.settle();
  assert.equal(now().width, 200, 'each is one step');
  source.close();
});

test('colors that a file names are taken, painted on and chosen like any other', async () => {
  const elements = [shape('a', 'rectangle', 0, 0, 120, 80), { ...shape('b', 'rectangle', 200, 0, 120, 80), strokeColor: 'red', backgroundColor: 'rgb(10, 20, 30)' }, { ...shape('photo', 'image', 400, 0, 120, 80), fileId: null }];
  const source = await seeded({ load: async () => ({ text: fileOf(elements), version: '1' }) });
  const screen = await open(source, broad);
  const looks = id => { const { strokeColor, backgroundColor } = byId(drawingOf(source), id); return [strokeColor, backgroundColor]; };
  const [a, b, photo] = ['a', 'b', 'photo'].map(id => middleOf(screen, id));
  tap(screen, [a[0] - 60, a[1]]);
  await screen.settle();
  keysOf(screen).letter('I');
  await screen.settle();
  await clicks(screen, [photo, b]);
  assert.equal(looks('a')[1], '#0a141e', 'a picture has none to give and does not end it');
  assert.deepEqual(source.getState().selectedIds, ['a']);
  await clicks(screen, [b]);
  assert.deepEqual(source.getState().selectedIds, ['b'], 'it takes one color');
  await click(screen, 'board-selection-brush');
  await clicks(screen, [a]);
  assert.deepEqual(looks('a'), ['#ff0000', '#0a141e']);
  source.close();
});

test('a stroke drawn to the left is sized and turned where it stands', async () => {
  const stroke = { ...newStroke([[300, 200], [240, 180], [180, 240]], [0.5, 0.5, 0.5], DEFAULT_STYLE, 0), id: 'pen' };
  const source = await seeded({ load: async () => ({ version: '1', text: fileOf([stroke]) }) });
  const screen = await open(source, broad);
  const typed = async (name, value) => {
    const field = () => screen.getByTestId(`board-style-panel-${name}`);
    screen.type(field(), value);
    screen.submit(field());
    await screen.settle();
  };
  const boxNow = () => boundsOf(byId(drawingOf(source), 'pen'));
  assert.deepEqual(boxNow(), { x: 180, y: 180, width: 120, height: 60 });
  keysOf(screen).selectAll();
  await screen.settle();
  await more(screen);
  await typed('width', '240');
  assert.deepEqual(boxNow(), { x: 180, y: 180, width: 240, height: 60 });
  await typed('angle', '180');
  const { x, y, width, height } = boxNow();
  assert.deepEqual([x, y, width, height].map(Math.round), [180, 180, 240, 60]);
  source.close();
});

test('with the grid what is drawn, moved and clicked goes to its lines, but not with Command held; it is there on the next board and no file is changed for it', async () => {
  const storage = device();
  const source = await blank({ storage });
  const screen = await open(source, broad);
  const letter = async key => { keysOf(screen).letter(key); await screen.settle(); };
  const isRound = (...numbers) => numbers.every(number => Math.abs(number / 20 - Math.round(number / 20)) < 1e-9);
  const grid = () => screen.queryAll(node => node.tag === 'canvas').length;
  const before = grid();
  await letter('#');
  assert.equal(grid(), before + 1);
  await letter('r');
  drag(screen, [503, 207], [618, 291]);
  await screen.settle();
  const box = () => alive(source)[0];
  assert.ok(isRound(box().x, box().y, box().width, box().height), JSON.stringify([box().x, box().y, box().width, box().height]));
  const [x, y] = middleOf(screen, box().id);
  const was = box().x;
  drag(screen, [x, y], [x + 33, y + 4]);
  await screen.settle();
  assert.deepEqual([box().x - was, isRound(box().y)], [40, true]);
  keysOf(screen).press('ArrowRight');
  await screen.settle();
  assert.equal(box().x - was, 60);
  drag(screen, [x + 60, y], [x + 93, y], { metaKey: true });
  await screen.settle();
  assert.equal(isRound(box().x), false);
  await letter('l');
  await clicks(screen, [[503, 407], [611, 433], [611, 433]]);
  const line = alive(source)[1];
  assert.ok(isRound(line.x, line.y, ...line.points.flat()));
  assert.equal(drawingOf(source).appState.gridModeEnabled, undefined);
  await source.close();
  const next = await blank({ storage, key: 'another' });
  const other = await open(next, broad);
  assert.equal(other.queryAll(node => node.tag === 'canvas').length, before + 1);
  next.close();
  const file = JSON.parse(fileOf([]));
  const theirs = await seeded({ load: async () => ({ text: JSON.stringify({ ...file, appState: { gridModeEnabled: true, gridSize: 50 } }), version: '1' }) });
  const third = await open(theirs, broad);
  third.press(third.getByTestId('board-tool-rectangle'));
  drag(third, [503, 207], [618, 291]);
  await third.settle();
  assert.equal(alive(theirs)[0].width % 50, 0, 'as the file has it');
  theirs.close();
});

test('a slider that is dragged is one step to undo, also when its last value comes after its end; dragged again it is another', async () => {
  const source = await seeded({ load: async () => ({ text: fileOf([shape('a', 'rectangle', 0, 0, 120, 60)]), version: '1' }) });
  const screen = await open(source, broad);
  tap(screen, middleOf(screen, 'a'));
  await screen.settle();
  await more(screen);
  const slider = () => screen.getByTestId('board-style-panel-opacity');
  const drag = async (values, last) => {
    screen.fire(slider(), 'onSliderPress');
    for (const value of values) screen.slide(slider(), value);
    screen.host.__lingxiaReleasePress();
    screen.rerender({});
    screen.slide(slider(), last);
    await screen.settle();
  };
  const opacity = () => alive(source)[0].opacity;
  await drag([80, 70], 60);
  await new Promise(resolve => setTimeout(resolve, 1_050));
  await drag([50], 40);
  assert.equal(opacity(), 40);
  await click(screen, 'board-undo');
  assert.equal(opacity(), 60);
  await click(screen, 'board-undo');
  assert.equal(opacity(), 100);
  source.close();
});

const pairOf = (more = []) => seeded({ load: async () => ({ version: '1', text: fileOf([shape('a', 'rectangle', 0, 0, 120, 70), shape('b', 'rectangle', 300, 0, 120, 70), ...more]) }) });

test('a width that is typed is for the shape it was typed for, whatever is pressed next', async () => {
  for (const isOnShape of [true, false]) {
    const source = await pairOf();
    const screen = await open(source, broad);
    tap(screen, middleOf(screen, 'a'));
    await screen.settle();
    await more(screen);
    screen.type(screen.getByTestId('board-style-panel-width'), '260');
    const [x, y] = middleOf(screen, 'b');
    tap(screen, isOnShape ? [x, y] : [x, y + 250]);
    await screen.settle();
    assert.deepEqual(['a', 'b'].map(id => byId(drawingOf(source), id).width), [260, 120]);
    await click(screen, 'board-undo');
    assert.equal(byId(drawingOf(source), 'a').width, 120, 'the first undo takes it back');
    source.close();
  }
});

test('a slider moved for one shape and then for another is two steps', async () => {
  const source = await pairOf();
  const screen = await open(source, broad);
  const slide = async (id, to) => {
    tap(screen, middleOf(screen, id));
    await screen.settle();
    await more(screen);
    screen.slide(screen.getByTestId('board-style-panel-opacity'), to);
    await screen.settle();
  };
  await slide('a', 50);
  await slide('b', 50);
  await click(screen, 'board-undo');
  assert.deepEqual(['a', 'b'].map(id => byId(drawingOf(source), id).opacity), [50, 100]);
  source.close();
});

test('a drag back to the start with the brush still moves only the paper', async () => {
  const source = await pairOf();
  source.edit(plan => plan.style('a', { strokeColor: '#e03131' }));
  const screen = await open(source, broad);
  tap(screen, middleOf(screen, 'a'));
  await screen.settle();
  await click(screen, 'board-selection-brush');
  const [x, y] = middleOf(screen, 'b');
  for (const [phase, dx] of [['down', 0], ['move', 80], ['move', 2], ['up', 2]]) {
    screen.pointer(surface(screen), { phase, x: x + dx, y, pointerType: 'mouse', ...broad.viewport });
  }
  await screen.settle();
  assert.equal(byId(drawingOf(source), 'b').strokeColor, '#1e1e1e');
  assert.equal(middleOf(screen, 'b')[0], x + 2);
  source.close();
});

test('the brush paints with a tap: a drag moves the paper, a pinch zooms, and what a shape does not have is left as it is', async () => {
  const words = { ...shape('words', 'text', 0, 160, 100, 45), text: 'Title', originalText: 'Title', fontSize: 36, textAlign: 'center' };
  const corner = { ...shape('corner', 'arrow', 200, 160, 200, 100), points: [[0, 0], [200, 0], [200, 100]], elbowed: true, startArrowhead: 'circle', endArrowhead: 'triangle', startBinding: null, endBinding: null, roundness: null };
  const source = await pairOf([words, corner]);
  source.edit(plan => plan.style('a', { strokeColor: '#e03131' }));
  const screen = await open(source, { ...broad, pointer: 'coarse' });
  const finger = { pointerType: 'touch', ...broad.viewport };
  const send = (phase, [x, y], timeStamp) => screen.pointer(surface(screen), { phase, x, y, timeStamp, ...finger });
  const color = id => byId(drawingOf(source), id).strokeColor;
  tap(screen, middleOf(screen, 'a'), 1, finger);
  await screen.settle();
  await click(screen, 'board-selection-brush');

  const from = middleOf(screen, 'b');
  drag(screen, from, [from[0] - 90, from[1] + 40], finger);
  await screen.settle();
  const to = middleOf(screen, 'b');
  assert.ok(Math.abs(to[0] - from[0] + 90) < 2 && Math.abs(to[1] - from[1] - 40) < 2, 'the paper went along');

  send('down', to, 1000);
  send('cancel', to, 1030);
  for (const [phase, scale, timeStamp] of [['start', 1, 1030], ['move', 1.4, 1100], ['end', 1, 1900]]) screen.pinch(surface(screen), { phase, scale, timeStamp, x: to[0], y: to[1], ...broad.viewport });
  await screen.settle();
  assert.equal(color('b'), '#1e1e1e');

  for (const id of ['words', 'corner', 'b']) {
    const [x, y] = middleOf(screen, id);
    tap(screen, id === 'corner' ? [x, y - byId(drawingOf(source), id).height * 0.7] : [x, y], 1, finger);
    await screen.settle();
  }
  assert.deepEqual(['words', 'corner', 'b'].map(color), ['#e03131', '#e03131', '#e03131']);
  const { fontSize, textAlign } = byId(drawingOf(source), 'words');
  assert.deepEqual([fontSize, textAlign], [36, 'center']);
  const { elbowed, points, startArrowhead, endArrowhead } = byId(drawingOf(source), 'corner');
  assert.deepEqual([elbowed, points.length, startArrowhead, endArrowhead], [true, 3, 'circle', 'triangle']);
  source.close();
});

test('while a window is open over the board, its keys do nothing to the drawing', async () => {
  const source = await pairOf();
  const screen = await open(source, broad);
  tap(screen, middleOf(screen, 'a'));
  await screen.settle();
  const file = JSON.stringify(drawingOf(source).elements);
  await fromMenu(screen, middleOf(screen, 'a'), 'savePicture');
  for (const key of ['Mod+D', 'Mod+Shift+L', 'Mod+Z', '2', 'Mod+K', 'Mod+Enter']) {
    screen.command(key);
    await screen.settle();
  }
  assert.equal(JSON.stringify(drawingOf(source).elements), file);
  assert.ok(there(screen, 'board-export') && !there(screen, 'board-text') && !there(screen, 'board-link-field'));
  source.close();
});

test('several are given a width together, and keep how they stand to each other', async () => {
  const source = await pairOf();
  const screen = await open(source, broad);
  keysOf(screen).selectAll();
  await screen.settle();
  await more(screen);
  assert.ok(!there(screen, 'board-style-panel-angle'));
  const field = () => screen.getByTestId('board-style-panel-width');
  assert.equal(field().props.inputValue, '420');
  screen.type(field(), '840');
  screen.submit(field());
  await screen.settle();
  assert.deepEqual(['a', 'b'].map(id => { const { x, width, height } = byId(drawingOf(source), id); return [x, width, height]; }), [[0, 240, 140], [600, 240, 140]]);
  const height = () => screen.getByTestId('board-style-panel-height');
  screen.type(height(), '35');
  screen.submit(height());
  await screen.settle();
  assert.equal(field().props.inputValue, '210');
  assert.equal(byId(drawingOf(source), 'b').height, 35);
  source.close();
});
