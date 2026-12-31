// What a person does with the whole board or a selection, from its menu and its keys.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { alive, at, broad, fileOf, keysOf, middleOf, open, press, seeded, surface, tap } from '../testing/board.mjs';
import { byId, reader, shape } from '../testing/make.mjs';

const has = (screen, id) => screen.queryAll(node => node.testId === id).length > 0;
const click = async (screen, id) => {
  screen.press(screen.getByTestId(id));
  await screen.settle();
};
const PATH = 'lx://usercache/picture.png';
const says = (screen, words) => screen.queryAll(node => words.test(node.text ?? '')).length > 0;

const menuAt = async (screen, [x, y]) => {
  screen.pointer(surface(screen), { phase: 'hover', x, y, pointerType: 'mouse', ...at });
  screen.fire(surface(screen).parent, 'onContextMenu', JSON.stringify({ pageX: x, pageY: y, pointer: 'mouse' }));
  await screen.settle();
};
const settled = () => new Promise(resolve => setTimeout(resolve, 120));

const three = () => seeded({ load: async () => ({ text: fileOf([shape('a', 'rectangle', 0, 0, 120, 60), shape('b', 'rectangle', 200, 90, 120, 80, { backgroundColor: '#a5d8ff' }), shape('c', 'rectangle', 400, 40, 120, 60)]), version: '1' }) });

test('Command+Shift with an arrow lines the selection up at the top or the bottom', async () => {
  const source = await three();
  const screen = await open(source, broad);
  keysOf(screen).selectAll();
  await screen.settle();
  const edges = () => alive(source).map(({ y, height }) => [y, y + height]);
  screen.command('Mod+Shift+ArrowUp');
  await screen.settle();
  assert.deepEqual(edges().map(([top]) => top), [0, 0, 0]);
  screen.command('Mod+Shift+ArrowDown');
  await screen.settle();
  assert.deepEqual(edges().map(([, bottom]) => bottom), [80, 80, 80]);
  assert.deepEqual(alive(source).map(({ id }) => id), ['a', 'b', 'c'], 'their order stays');
  source.close();
});

test('Command+Shift with > or < makes each of the picked words a step larger or smaller, and back to what they were', async () => {
  const source = await seeded();
  const screen = await open(source, broad);
  source.apply([{ op: 'update', id: 'session-text', set: { fontSize: 28 } }], { by: 'person' });
  keysOf(screen).selectAll();
  await screen.settle();
  const sizes = () => ['login-text', 'session-text'].map(id => byId(source.getState().drawing, id).fontSize);
  const go = async (...keys) => {
    for (const key of keys) {
      screen.command(`Mod+Shift+${key}`);
      await screen.settle();
    }
    return sizes();
  };
  assert.deepEqual(await go('.'), [22, 30.8]);
  assert.deepEqual(await go(','), [20, 28]);
  assert.deepEqual(await go(',', ',', ',', '.', '.', '.'), [20, 28], 'also from smaller to larger');
  source.undo();
  assert.ok(sizes()[0] < 20, 'each press is a step of its own');
  source.close();
});

test('brackets move what is picked over and under the others, as the menu does', async () => {
  const source = await seeded({ load: async () => ({ text: fileOf(['a', 'b', 'c'].map((id, i) => shape(id, 'rectangle', i * 60, 0, 200, 80, { backgroundColor: '#a5d8ff' }))), version: '1' }) });
  const screen = await open(source, broad);
  const [x, y] = middleOf(screen, 'a');
  tap(screen, [x - 60, y]);
  await screen.settle();
  for (const [letter, order] of [[']', 'bac'], ['}', 'bca'], ['[', 'bac'], ['{', 'abc']]) {
    keysOf(screen).letter(letter);
    await screen.settle();
    assert.equal(alive(source).map(({ id }) => id).join(''), order, letter);
  }
  source.close();
});

test('Cut takes off what the clipboard has: a frame with what is in it, nothing locked, and nothing at all when it is refused', async () => {
  const elements = [shape('in', 'rectangle', 20, 60, 90, 60), { ...shape('kept', 'rectangle', 150, 60, 90, 60), locked: true }, { ...shape('f', 'frame', 0, 0, 300, 200), name: 'Sprint' }].map(each => ({ ...each, frameId: each.id === 'f' ? null : 'f' }));
  for (const isRefused of [true, false]) {
    const source = await seeded({ load: async () => ({ text: fileOf(elements), version: '1' }) });
    const screen = await open(source, broad);
    if (isRefused) screen.host.__lingxiaCopy = () => {
      queueMicrotask(() => screen.host.__lingxiaCopied(7, false));
      return 7;
    };
    const [x, y] = middleOf(screen, 'f');
    tap(screen, [x, y - 100 * (middleOf(screen, 'kept')[0] - middleOf(screen, 'in')[0]) / 130]);
    await screen.settle();
    assert.deepEqual([...source.getState().selectedIds], ['f']);
    await menuAt(screen, middleOf(screen, 'in'));
    await click(screen, 'board-menu-cut');
    const ids = alive(source).map(({ id }) => id).sort();
    if (isRefused) {
      assert.deepEqual(ids, ['f', 'in', 'kept']);
      assert.ok(says(screen, /Nothing was cut/));
    } else {
      assert.deepEqual(ids, ['kept']);
      assert.deepEqual(JSON.parse(screen.clipboard[0].text).elements.map(({ id }) => id).sort(), ['f', 'in']);
    }
    source.close();
  }
});

test('the paper gets another color from the menu of the empty board, and Undo gives the old one back', async () => {
  const source = await three();
  const screen = await open(source, broad);
  const color = () => source.getState().drawing.appState.viewBackgroundColor;
  await menuAt(screen, [600, 640]);
  press(screen, 'Paper');
  await screen.settle();
  await click(screen, 'board-menu-paper-cream');
  assert.equal(color(), '#fffce8');
  source.undo();
  assert.equal(color(), '#ffffff');
  source.close();
});

test('Enter with a tool puts a shape in the middle of the view with its words open, the next one beside it', async () => {
  const source = await three();
  const screen = await open(source, broad);
  const keys = keysOf(screen);
  for (const [letter, words] of [['r', 'One'], ['r', 'Two'], ['n', 'Three'], ['t', 'Four']]) {
    keys.letter(letter);
    await screen.settle();
    keys.press('Enter');
    await screen.settle();
    screen.type(screen.getByTestId('board-text'), words);
    screen.key(screen.getByTestId('board-text'), 'Escape');
    await screen.settle();
  }
  const made = alive(source).slice(3);
  assert.deepEqual(made.filter(({ type }) => type === 'text').map(({ originalText }) => originalText).sort(), ['Four', 'One', 'Three', 'Two']);
  const shapes = made.filter(({ type }) => type !== 'text');
  assert.deepEqual(shapes.map(({ type }) => type), ['rectangle', 'rectangle', 'stickynote']);
  assert.equal(new Set(shapes.map(({ x, y }) => `${Math.round(x)} ${Math.round(y)}`)).size, 3);
  const [x, y] = middleOf(screen, shapes[0].id);
  assert.ok(Math.abs(x - broad.viewport.width / 2) < 130 && Math.abs(y - 350) < 30, `it is at ${x}, ${y}`);
  source.close();
});

test('the selection is saved as a picture where the person says, and a failure is told', async () => {
  const kept = globalThis.lx;
  const asked = [];
  let error = null;
  globalThis.lx = { ...kept, pick: { saveFile: async options => { asked.push(options); if (error) throw error; return { status: 'ok' }; } } };
  const { error: log } = console;
  try {
    const source = await three();
    const screen = await open(source, broad);
    let token;
    screen.host.__lingxiaCanvasToImage = given => { token = given; return true; };
    tap(screen, middleOf(screen, 'b'));
    await screen.settle();
    const save = async () => {
      await menuAt(screen, middleOf(screen, 'b'));
      await click(screen, 'board-menu-savePicture');
      await click(screen, 'board-export-save');
      const [canvas] = screen.queryAll(node => node.tag === 'canvas' && node.props.opacity === 0);
      screen.layout(canvas, { width: canvas.props.width, height: canvas.props.height });
      screen.host.__lingxiaTakeCanvas();
      screen.host.__lingxiaCanvasPicture(token, PATH);
      await settled();
      await screen.settle();
      return canvas;
    };
    const canvas = await save();
    assert.ok(canvas.props.width < 200, 'only what is selected is on it');
    assert.deepEqual([asked[0].suggestedName, asked[0].from], ['Flow.png', PATH]);
    assert.ok(!has(screen, 'board-problem'));
    error = new Error('full');
    console.error = () => {};
    await save();
    assert.ok(says(screen, /picture could not be made/));
    source.close();
  } finally {
    globalThis.lx = kept;
    console.error = log;
  }
});

test('an undo that leaves an agent’s words says whose they are', async () => {
  const source = await three();
  const screen = await open(source, broad);
  source.edit(plan => plan.shape('new', 'rectangle', [0, 200, 150, 80]), { by: 'person' });
  reader(source, { id: 'ada', label: 'Ada' }).edit(plan => plan.setText('new', 'Hello'), { mode: 'direct' });
  await screen.settle();
  await click(screen, 'board-undo');
  assert.ok(says(screen, /Ada’s words stay/));
  assert.equal(byId(source.getState().drawing, 'new'), undefined);
  source.close();
});

test('what is selected goes on the clipboard as a picture', async () => {
  const kept = globalThis.lx;
  const written = [];
  globalThis.lx = { ...kept, clipboard: { ...kept?.clipboard, write: async item => void written.push(item) } };
  try {
    const source = await three();
    const screen = await open(source, broad);
    let token;
    screen.host.__lingxiaCanvasToImage = given => { token = given; return true; };
    tap(screen, middleOf(screen, 'b'));
    await screen.settle();
    screen.command('Mod+Shift+P');
    await screen.settle();
    const [canvas] = screen.queryAll(node => node.tag === 'canvas' && node.props.opacity === 0);
    screen.layout(canvas, { width: canvas.props.width, height: canvas.props.height });
    screen.host.__lingxiaTakeCanvas();
    screen.host.__lingxiaCanvasPicture(token, PATH);
    await settled();
    await screen.settle();
    assert.deepEqual(written, [{ kind: 'image', path: PATH }]);
    source.close();
  } finally {
    globalThis.lx = kept;
  }
});

test('a style is copied and pasted, and what is picked flipped, from the keyboard', async () => {
  const source = await three();
  const screen = await open(source, broad);
  tap(screen, middleOf(screen, 'b'));
  await screen.settle();
  screen.command('Mod+Shift+C');
  tap(screen, middleOf(screen, 'a'));
  await screen.settle();
  screen.command('Mod+Shift+V');
  await screen.settle();
  assert.equal(byId(source.getState().drawing, 'a').backgroundColor, '#a5d8ff');
  keysOf(screen).selectAll();
  await screen.settle();
  keysOf(screen).letter('H');
  await screen.settle();
  assert.deepEqual(['a', 'b', 'c'].map(id => Math.round(byId(source.getState().drawing, id).x)), [400, 200, 0]);
  assert.notEqual(screen.getByTestId('board-tool-hand').props.ariaPressed, 1, 'a capital is not the tool');
  source.close();
});

test('all that is locked is unlocked at once, and what a frame holds is picked together', async () => {
  const framed = [shape('f', 'frame', 0, 0, 400, 300), ...['a', 'b'].map((id, i) => ({ ...shape(id, 'rectangle', 20 + i * 180, 40, 120, 60), frameId: 'f' })), { ...shape('c', 'rectangle', 500, 40, 120, 60), locked: true }];
  const source = await seeded({ load: async () => ({ text: fileOf(framed), version: '1' }) });
  const screen = await open(source, broad);
  const [x, y] = middleOf(screen, 'f');
  await menuAt(screen, [x, y + 300]);
  await click(screen, 'board-menu-unlockAll');
  assert.equal(byId(source.getState().drawing, 'c').locked, false);
  tap(screen, [x - 199, y]);
  await screen.settle();
  assert.deepEqual([...source.getState().selectedIds], ['f']);
  await menuAt(screen, [x - 199, y]);
  await click(screen, 'board-menu-selectInside');
  assert.deepEqual([...source.getState().selectedIds].sort(), ['a', 'b']);
  source.close();
});

test('an arrow at words ends at the shape that is put around them, and goes where it goes', async () => {
  const words = { ...shape('words', 'text', 300, 0, 100, 45), text: 'Title', originalText: 'Title', fontSize: 36 };
  const source = await seeded({ load: async () => ({ version: '1', text: fileOf([shape('from', 'rectangle', 0, 0, 120, 70), words]) }) });
  source.edit(plan => plan.arrow('arrow', 'from', 'words'));
  const screen = await open(source, broad);
  const arrow = () => byId(source.getState().drawing, 'arrow');
  assert.equal(arrow().endBinding.elementId, 'words');
  tap(screen, middleOf(screen, 'words'));
  await screen.settle();
  await menuAt(screen, middleOf(screen, 'words'));
  await click(screen, 'board-menu-shapeAround');
  const [around] = source.getState().selectedIds;
  assert.equal(arrow().endBinding.elementId, around);
  const end = () => { const { x, y, points } = arrow(); return [x + points.at(-1)[0], y + points.at(-1)[1]]; };
  const was = end();
  source.edit(plan => plan.move(around, 0, 200));
  assert.ok(end()[1] > was[1] + 100);
  source.close();
});

test('the words of a shape come out where they stand, and a shape put around them takes them in again', async () => {
  const source = await seeded();
  const screen = await open(source, broad);
  const words = () => alive(source).find(({ originalText }) => originalText === 'Login');
  const was = words();
  tap(screen, middleOf(screen, 'login'));
  await screen.settle();
  await menuAt(screen, middleOf(screen, 'login'));
  await click(screen, 'board-menu-wordsOut');
  assert.deepEqual([words().containerId, Math.round(words().x), Math.round(words().y)], [null, Math.round(was.x), Math.round(was.y)]);
  assert.deepEqual([...source.getState().selectedIds], [words().id]);
  await menuAt(screen, middleOf(screen, words().id));
  await click(screen, 'board-menu-shapeAround');
  const around = byId(source.getState().drawing, words().containerId);
  assert.deepEqual([around.type, [...source.getState().selectedIds]], ['rectangle', [around.id]]);
  assert.ok(Math.abs(words().y - was.y) < 2);
  assert.ok(around.x < words().x && around.x + around.width > words().x + words().width);
  // Out again, and with an empty shape beside them they go into that one.
  await click(screen, 'board-undo');
  source.edit(plan => plan.shape('empty', 'diamond', [around.x, around.y + 300, 240, 140]));
  await screen.settle();
  tap(screen, middleOf(screen, words().id));
  tap(screen, middleOf(screen, 'empty'), 1, { shiftKey: true });
  await screen.settle();
  await menuAt(screen, middleOf(screen, 'empty'));
  assert.ok(!has(screen, 'board-menu-shapeAround'), 'one or the other');
  await click(screen, 'board-menu-wordsIn');
  assert.deepEqual([words().containerId, [...source.getState().selectedIds]], ['empty', ['empty']]);
  await click(screen, 'board-undo');
  assert.equal(words().containerId, null);
  source.close();
});

test('everything of the same kind and colors is picked at once', async () => {
  const load = async () => ({ text: fileOf([shape('a', 'rectangle', 0, 0, 120, 60), shape('b', 'rectangle', 200, 0, 120, 60), shape('c', 'rectangle', 400, 0, 120, 60, { backgroundColor: '#a5d8ff' }), shape('d', 'ellipse', 0, 100, 120, 60), { ...shape('e', 'rectangle', 200, 100, 120, 60), locked: true }]), version: '1' });
  const source = await seeded({ load });
  const screen = await open(source, broad);
  tap(screen, middleOf(screen, 'c'));
  await screen.settle();
  await menuAt(screen, middleOf(screen, 'c'));
  assert.ok(!has(screen, 'board-menu-selectAlike'), 'there is no other');
  await click(screen, 'board-menu-copy');
  tap(screen, middleOf(screen, 'a'));
  await screen.settle();
  await menuAt(screen, middleOf(screen, 'a'));
  await click(screen, 'board-menu-selectAlike');
  assert.deepEqual([...source.getState().selectedIds].sort(), ['a', 'b']);
  source.close();
});

test('the export window shows what is picked, keeps how it was wanted, and saves the drawing itself to be edited again', async () => {
  const kept = globalThis.lx;
  const files = new Map();
  const asked = [];
  globalThis.lx = { ...kept, fs: { ...kept?.fs, write: async (path, text) => void files.set(path, text) }, pick: { saveFile: async options => void asked.push(options) } };
  try {
    const source = await three();
    const screen = await open(source, broad);
    const at = id => screen.getByTestId(`board-export-${id}`).props;
    tap(screen, middleOf(screen, 'b'));
    await screen.settle();
    await menuAt(screen, middleOf(screen, 'b'));
    await click(screen, 'board-menu-savePicture');
    assert.ok(at('preview').width < 200, 'only what is picked');
    press(screen, 'SVG');
    await screen.settle();
    assert.ok(!has(screen, 'board-export-scale'));
    screen.toggle(screen.getByTestId('board-export-dark'), true);
    await screen.settle();
    await click(screen, 'board-export-save');
    await settled();
    const [[path, svg]] = [...files];
    assert.deepEqual([asked[0].suggestedName, asked[0].from], ['Flow.svg', path]);
    assert.match(svg, /^<svg/);
    assert.ok(!svg.includes('#a5d8ff'), 'its colors are the dark ones');
    keysOf(screen).press('Escape');
    await screen.settle();
    await menuAt(screen, [640, 600]);
    await click(screen, 'board-menu-savePicture');
    assert.ok(!has(screen, 'board-export-scale'), 'an SVG again');
    assert.ok(at('preview').width > 200, 'all of it');
    await click(screen, 'board-export-save');
    await settled();
    assert.equal(files.get(asked[1].from).match(/<g data-id|<g id|<path/g).length > svg.match(/<g data-id|<g id|<path/g).length, true, 'the file too');
    await menuAt(screen, [640, 600]);
    await click(screen, 'board-menu-savePicture');
    press(screen, 'Drawing');
    await screen.settle();
    assert.ok(!has(screen, 'board-export-copy'));
    await click(screen, 'board-export-save');
    await settled();
    assert.equal(asked[2].suggestedName, 'Flow.excalidraw');
    assert.deepEqual(JSON.parse(files.get(asked[2].from)).elements.map(({ id }) => id), ['a', 'b', 'c']);
    source.close();
  } finally {
    globalThis.lx = kept;
  }
});

test('anything the board can do is found by its name and done, and meanwhile no key reaches the drawing', async () => {
  const source = await three();
  const screen = await open(source, broad);
  tap(screen, middleOf(screen, 'b'));
  await screen.settle();
  const find = async (words, key = 'Enter') => {
    screen.command('Mod+/');
    await screen.settle();
    const line = () => screen.getByTestId('board-commands-search');
    if (words) screen.type(line(), words);
    await screen.settle();
    if (key) screen.key(line(), key);
    await screen.settle();
  };
  await find('send to b');
  assert.equal(has(screen, 'board-commands'), false);
  assert.deepEqual(alive(source).map(({ id }) => id), ['b', 'a', 'c']);
  await find('paper: pale b');
  assert.equal(source.getState().drawing.appState.viewBackgroundColor, '#f5faff');
  await find('ellipse');
  assert.equal(screen.getByTestId('board-tool-ellipse').props.ariaPressed, 1);
  await find('undo');
  await find('undo');
  assert.deepEqual(alive(source).map(({ id }) => id), ['a', 'b', 'c']);
  await find('', '');
  keysOf(screen).selectAll();
  screen.command('Mod+D');
  await screen.settle();
  assert.equal(alive(source).length, 3);
  source.close();
});

test('words that an undo puts back into their shape are picked as that shape', async () => {
  const source = await seeded();
  const screen = await open(source, broad);
  tap(screen, middleOf(screen, 'login'));
  await screen.settle();
  await menuAt(screen, middleOf(screen, 'login'));
  await click(screen, 'board-menu-wordsOut');
  assert.notDeepEqual([...source.getState().selectedIds], ['login']);
  await click(screen, 'board-undo');
  assert.deepEqual([...source.getState().selectedIds], ['login']);
  await click(screen, 'board-selection-more');
  assert.ok(has(screen, 'board-selection-wordsOut'));
  source.close();
});

test('the menu opened beside what is picked is the one of the board', async () => {
  const source = await three();
  const screen = await open(source, broad);
  const [x, y] = middleOf(screen, 'b');
  tap(screen, [x, y]);
  await screen.settle();
  await menuAt(screen, [x, y + 200]);
  assert.ok(has(screen, 'board-menu-grid') && !has(screen, 'board-menu-duplicate'));
  assert.equal(source.getState().selectedIds.length, 0);
  source.close();
});
