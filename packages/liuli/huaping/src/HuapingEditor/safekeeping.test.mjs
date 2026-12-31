// What a person cuts, types or opens at the board does not get lost on the way.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { setLx } from '@lingxia/logic/testing';
import { serializeDrawing, sketch } from '../schema/index.ts';
import { createHuapingSource } from '../source/source.ts';
import { writtenIn } from '../schema/ops.ts';
import { createHuapingSources } from '../source/sources.ts';
import { alive, at, broad, drag, fileOf, fromMenu, keysOf, middleOf, named, open, press, saved, seeded, surface, tap } from '../testing/board.mjs';
import { drawn, layBoard, renderPage } from '../testing/harness.mjs';
import { answerConflict, byId, flow, shape } from '../testing/make.mjs';
import { slowly } from '../testing/world.mjs';

const isThere = (screen, testId) => screen.queryAll(node => node.testId === testId).length > 0;
const wordsOf = node => node.props.text ?? node.text;

/** A board that the page holds, which writes down what it hands over. */
async function own(value, { extra = '', before = '', check = '' } = {}) {
  const screen = await renderPage(
    linked => `import { useLocal, useRef } from '@lingxia/view';
import { HuapingEditor, useHuapingNav } from ${JSON.stringify(`${linked}/src/HuapingEditor/HuapingEditor`)};
export function render() {
  const nav = useHuapingNav();
  const out = useLocal('');
  ${before}
  return <page>${extra}
    <HuapingEditor defaultDrawing={${JSON.stringify(value)}} nav={nav} onChange={drawing => { ${check} out.set(JSON.stringify([...drawing.elements, ...(drawing.unreadElements ?? []).map(() => ({ id: 'unread' }))])); }} data-testid="board" className="grow" />
    <text data-testid="out">{out.value}</text>
  </page>;
}`,
    { env: broad },
  );
  await screen.settle();
  layBoard(screen, 'board', broad.viewport.width, broad.viewport.height);
  return { screen, keys: keysOf(screen), saved: () => JSON.parse(wordsOf(screen.getByTestId('out'))) };
}

const photo = (id, x, letter) => ({ element: { ...shape(id, 'image', x, 0, 160, 120), fileId: `${id}-file`, status: 'saved', scale: [1, 1], crop: null }, file: { id: `${id}-file`, mimeType: 'image/png', dataURL: `data:image/png;base64,${letter.repeat(2_200_000)}`, created: 1 } });

test('photos cut from one board are pasted on another, and on the same one opened again, though their page is gone', async () => {
  const photo = letter => ({ id: `f${letter}`, mimeType: 'image/jpeg', dataUrl: `data:image/jpeg;base64,${letter.repeat(1_400_000)}`, width: 100, height: 100 });
  const from = createHuapingSource({ key: 'flow' });
  await from.open();
  from.apply(sketch().image('a', photo('A'), [0, 0, 100, 100]).image('b', photo('B'), [200, 0, 100, 100]).ops(), { by: 'person' });
  const screen = await open(from, broad);
  keysOf(screen).selectAll();
  await screen.settle();
  keysOf(screen).cut();
  await screen.settle();
  const [{ text }] = screen.clipboard;
  assert.match(text, /\[huaping:/);
  assert.equal(alive(from).length, 0);
  const to = createHuapingSource({ key: 'flow' });
  await to.open();
  for (const source of [to, from]) {
    // A page has a memory of its own, with nothing in it of what was copied on another.
    const other = await open(source, broad);
    keysOf(other).paste({ text, files: [] });
    await other.settle();
    assert.equal(alive(source).filter(({ type }) => type === 'image').length, 2);
    assert.deepEqual(Object.values(source.getState().drawing.files).map(({ dataURL }) => dataURL.length).sort(), [1_400_023, 1_400_023]);
    assert.equal(source.getState().selectedIds.length, 2, 'they are picked');
    source.undo();
    assert.equal(alive(source).length, 0, 'one step');
  }
  await from.close({ force: true });
  await to.close({ force: true });
});

test('a picture too large for the clipboard is pasted as it was cut, whatever is selected in between', async () => {
  const [a, b] = [photo('a', 0, 'A'), photo('b', 300, 'B')];
  const text = JSON.stringify({ type: 'excalidraw', version: 2, elements: [a.element, b.element], files: { [a.file.id]: a.file, [b.file.id]: b.file } });
  const source = createHuapingSource({ key: 'flow', load: async () => ({ text, version: '1' }) });
  await source.open();
  const screen = await open(source, broad);
  const keys = keysOf(screen);
  tap(screen, middleOf(screen, 'a'));
  await screen.settle();
  keys.cut();
  await screen.settle();
  const [{ text: onClipboard }] = screen.clipboard;
  assert.equal(byId(source.getState().drawing, 'a'), undefined);
  // What the Delete key takes goes nowhere.
  tap(screen, middleOf(screen, 'b'));
  await screen.settle();
  keys.press('Backspace');
  await screen.settle();
  screen.press(screen.getByTestId('board-undo'));
  await screen.settle();
  keys.paste({ text: onClipboard, files: [] });
  await screen.settle();
  assert.deepEqual(alive(source).map(({ fileId }) => fileId).sort(), ['a-file', 'b-file']);

  keys.paste({ text: '1 selected [huaping:another-page]', files: [] });
  await screen.settle();
  assert.equal(alive(source).length, 2, 'words that stand for something are not pasted as words');
  assert.ok(isThere(screen, 'board-problem'));
  await source.close();
});

test('what is cut with the keyboard comes back with the board’s own Paste', async () => {
  const { screen, keys, saved } = await own(sketch().shape('old', 'rectangle', [0, 0, 120, 70], { text: 'Old' }).shape('dear', 'rectangle', [250, 0, 120, 70], { text: 'Dear' }).drawing());
  tap(screen, middleOf(screen, 'old'));
  await screen.settle();
  keys.copy();
  tap(screen, middleOf(screen, 'dear'));
  await screen.settle();
  keys.cut();
  await screen.settle();
  assert.ok(!saved().some(({ originalText }) => originalText === 'Dear'));
  await fromMenu(screen, [700, 600], 'paste');
  await screen.settle();
  assert.deepEqual(saved().flatMap(({ originalText }) => originalText ?? []).sort(), ['Dear', 'Old']);
});

test('what a board cannot read is told and handed over with every change', async () => {
  const odd = { id: 'odd', type: 'freedraw', x: 0, y: 0, width: 10, height: 10, points: [] };
  const { screen, saved } = await own(fileOf([shape('box', 'rectangle', 0, 0, 140, 70, { backgroundColor: '#a5d8ff' }), odd]));
  assert.ok(isThere(screen, 'board-unreadable'));
  const [x, y] = middleOf(screen, 'box');
  drag(screen, [x, y], [x + 40, y]);
  await screen.settle();
  assert.deepEqual(saved().map(({ id }) => id), ['box', 'unread']);
  assert.ok(isThere(screen, 'board-unreadable'), 'until the person puts it away');
});

test('a board the page holds tells of values it shows otherwise, until the person puts that away', async () => {
  const { screen } = await own(fileOf([shape('box', 'rectangle', 0, 0, 140, 70, { strokeColor: 7 })]));
  const isIn = node => node && (node.testId === 'board-repaired' || isIn(node.parent));
  screen.press(screen.queryAll(node => node.tag === 'button' && isIn(node))[0]);
  await screen.settle();
  assert.ok(!isThere(screen, 'board-repaired'));
});

for (const [how, fail] of [['throws', `if (isBroken.value) throw Error('too large');`], ['is rejected', `if (isBroken.value) return Promise.reject(Error('too large'));`]])
  test(`an onChange that ${how} is told, asks before leaving, and is called again by Retry`, async () => {
    const { screen, saved } = await own(flow(), { before: 'const isBroken = useLocal(true);', extra: `<button data-testid="mend" onClick={() => isBroken.set(false)}><text>Mend</text></button>`, check: fail });
    const { error } = console;
    console.error = () => {};
    const [x, y] = middleOf(screen, 'login');
    drag(screen, [x, y], [x + 40, y]);
    await screen.settle();
    console.error = error;
    assert.ok(isThere(screen, 'board-save-failed'));
    screen.requestLeave('back');
    await screen.settle();
    assert.ok(isThere(screen, 'board-leave'));
    press(screen, 'Keep drawing');
    screen.press(screen.getByTestId('mend'));
    await screen.settle();
    press(screen, 'Try again');
    await screen.settle();
    assert.ok(!isThere(screen, 'board-save-failed'));
    assert.ok(saved().some(({ id }) => id === 'login'));
  });

test('a board the page holds is left without a question once the page has answered for what was drawn', async () => {
  const { screen } = await own(flow(), {
    before: 'const waiting = useRef<(() => void)[]>([]);',
    check: 'if (waiting.current) return new Promise<void>(done => void waiting.current.push(done));',
    extra: `<button data-testid="answer" onClick={() => { for (const done of waiting.current) done(); }}><text>Answer</text></button>`,
  });
  const asks = () => isThere(screen, 'board-leave');
  const [x, y] = middleOf(screen, 'login');
  drag(screen, [x, y], [x + 40, y]);
  await screen.settle();
  screen.requestLeave('back');
  screen.advance(500);
  await screen.settle();
  assert.ok(asks());
  press(screen, 'Keep drawing');
  await screen.settle();
  screen.requestLeave('back');
  await screen.settle();
  assert.ok(!asks());
  screen.press(screen.getByTestId('answer'));
  await screen.settle();
  assert.ok(!asks() && screen.takeRequests().some(({ method }) => method === 'host.navigation.leave'));
});

const typing = async (options, before = () => {}) => {
  const source = await seeded(options);
  before(source);
  const screen = await open(source, broad);
  tap(screen, middleOf(screen, 'login'), 2);
  await screen.settle();
  screen.type(screen.getByTestId('board-text'), 'Long notes');
  await screen.settle();
  return { source, screen };
};
const newer = { text: serializeDrawing(sketch().shape('login', 'rectangle', [0, 0, 180, 80], { text: 'By a colleague' }).drawing()), version: '2' };
function growing() {
  let stored = { text: fileOf(flow().elements), version: '1' };
  return { load: async () => ({ ...stored }), save: async () => ({ status: 'saved', version: '3' }), change: () => (stored = newer) };
}

test('an onChange that takes no more says that the drawing is too large, and offers nothing that cannot help', async () => {
  const { screen } = await own(flow(), { check: `throw Error('VIEW_LIMIT: action "keep" payload too large (65536 JSON bytes)');` });
  const { error } = console;
  console.error = () => {};
  const [x, y] = middleOf(screen, 'login');
  drag(screen, [x, y], [x + 40, y]);
  await screen.settle();
  console.error = error;
  assert.ok(isThere(screen, 'board-save-failed'));
  assert.ok(screen.queryAll(node => /too large/.test(wordsOf(node) ?? '')).length);
  assert.ok(!screen.queryAll(node => wordsOf(node) === 'Try again').length);
});

test('a page that keeps the ops has what the board shows, also after a call whose answer was lost', async () => {
  const screen = await renderPage(
    linked => `import { useLocal } from '@lingxia/view';
import { HuapingEditor } from ${JSON.stringify(`${linked}/src/HuapingEditor/HuapingEditor`)};
import { applyOps, parseDrawing } from ${JSON.stringify(`${linked}/src/schema/index`)};
const start = parseDrawing(${JSON.stringify(serializeDrawing(flow()))}).drawing;
let kept = start;
let calls = 0;
export function render() {
  const out = useLocal('');
  const keep = async ops => {
    kept = applyOps(kept, JSON.parse(JSON.stringify(ops)), { lenient: true }).drawing;
    out.set(JSON.stringify([++calls, kept.elements.filter(({ isDeleted }) => !isDeleted).map(({ id, x }) => [id, x])]));
    if (calls === 2) throw Error('gone');
  };
  return <page><HuapingEditor defaultDrawing={start} onOps={keep} data-testid="board" className="grow" /><text data-testid="out">{out.value}</text></page>;
}`,
    { env: broad },
  );
  await screen.settle();
  layBoard(screen, 'board', broad.viewport.width, broad.viewport.height);
  const kept = () => JSON.parse(wordsOf(screen.getByTestId('out')));
  const { error } = console;
  console.error = () => {};
  const [x, y] = middleOf(screen, 'login');
  drag(screen, [x, y], [x + 40, y]);
  await screen.settle();
  const [, moved] = kept();
  assert.notDeepEqual(moved, flow().elements.map(({ id, x: was }) => [id, was]));
  screen.command('Mod+D');
  await screen.settle();
  assert.ok(isThere(screen, 'board-save-failed'));
  assert.equal(kept()[1].length, moved.length + 2);
  screen.press(screen.getByTestId('board-undo'));
  await screen.settle();
  console.error = error;
  assert.ok(!isThere(screen, 'board-save-failed'));
  assert.deepEqual(kept(), [4, moved], 'the call that failed came again, then what was done since');
});

test('a newer version that comes while words are typed is a question, not the end of the words', async () => {
  const { change, ...options } = growing();
  const { source, screen } = await typing(options);
  change();
  await source.refresh();
  await screen.settle();
  assert.equal(source.getState().saveStatus, 'conflict');
  assert.equal(screen.getByTestId('board-text').props.inputValue, 'Long notes');
  screen.blur(screen.getByTestId('board-text'));
  await screen.settle();
  assert.equal(byId(source.getState().drawing, 'login-text').originalText, 'Long notes');
  assert.equal(source.getState().saveStatus, 'conflict');
  await source.close({ force: true });
});

test('a newer version that came while words were typed stays a question when nothing comes of them: only a press answers it', async () => {
  const { change, ...options } = growing();
  const { source, screen } = await typing(options);
  change();
  await source.refresh();
  screen.type(screen.getByTestId('board-text'), 'Login');
  await screen.settle();
  const words = () => alive(source).filter(({ type }) => type === 'text').map(({ originalText }) => originalText);
  assert.deepEqual([source.getState().saveStatus, words()], ['conflict', ['Login', 'Session']]);
  // It asks the page for its words first.
  const answering = answerConflict(source, 'theirs');
  await screen.settle();
  assert.equal((await answering).status, 'settled');
  assert.deepEqual([source.getState().saveStatus, words()], ['saved', ['By a colleague']]);
  await source.close();
});

test('Undo while words are typed takes back the words, not what they are typed on', async () => {
  const { source, screen } = await typing({}, source => source.edit(plan => plan.move('login', 40, 0), { by: 'person' }));
  screen.press(screen.getByTestId('board-undo'));
  await screen.settle();
  assert.deepEqual([byId(source.getState().drawing, 'login-text').originalText, byId(source.getState().drawing, 'login').x], ['Login', 40]);
  screen.press(screen.getByTestId('board-redo'));
  await screen.settle();
  assert.equal(byId(source.getState().drawing, 'login-text').originalText, 'Long notes');
  await source.close({ force: true });
});

test('Redo brings back what was undone last, wherever that was asked for', async () => {
  const source = await seeded();
  const channels = [];
  const screen = await renderPage(
    linked => `import { useView } from '@lingxia/view';
import { HuapingEditor } from ${JSON.stringify(`${linked}/src/HuapingEditor/HuapingEditor`)};
export function render() {
  const { actions } = useView();
  return <page><HuapingEditor channel={actions.syncDrawing} drawingKey="flow" data-testid="board" className="grow" /></page>;
}`,
    { env: broad, channels: { syncDrawing: (params, channel) => { channels.push(channel); source.serve(params, channel); } } },
  );
  await screen.settle();
  layBoard(screen, 'board', broad.viewport.width, broad.viewport.height);
  const draw = async (tool, from, to) => {
    screen.press(screen.getByTestId(`board-tool-${tool}`));
    drag(screen, from, to);
    await screen.settle();
  };
  await draw('ellipse', [300, 450], [420, 540]);
  channels.at(-1).close({ code: 'E_NETWORK', message: 'offline' });
  await screen.settle();
  await draw('diamond', [500, 450], [620, 540]);
  screen.press(screen.getByTestId('board-undo'));
  press(screen, 'Connect again');
  await screen.settle();
  source.undo();
  await screen.settle();
  screen.press(screen.getByTestId('board-redo'));
  await screen.settle();
  assert.deepEqual(alive(source).slice(5).map(({ type }) => type), ['ellipse']);
  await source.close({ force: true });
});

test('a cut taken back with Escape leaves nothing to save or to undo', async () => {
  const crop = { x: 0, y: 0, width: 400, height: 200, naturalWidth: 400, naturalHeight: 400 };
  const picture = { ...shape('pic', 'image', 0, 0, 400, 200), fileId: 'file', status: 'saved', scale: [1, 1], crop };
  const source = createHuapingSource({ key: 'flow', load: async () => ({ text: fileOf([picture]), version: '1' }) });
  await source.open();
  const screen = await open(source, broad);
  const [x, y] = middleOf(screen, 'pic');
  tap(screen, [x, y], 2);
  await screen.settle();
  drag(screen, [x + 200, y], [x + 100, y]);
  await screen.settle();
  assert.equal(source.getState().canUndo, true);
  keysOf(screen).press('Escape');
  await screen.settle();
  assert.deepEqual([byId(source.getState().drawing, 'pic').crop, source.getState().canUndo], [crop, false]);
  await source.close({ force: true });
});

test('a picture of the board waits for the pictures on it', async () => {
  const image = { id: 'p1', mimeType: 'image/png', width: 100, height: 80, dataUrl: 'data:image/png;base64,iVBORw0KGgo=' };
  const { screen } = await own(sketch().shape('box', 'rectangle', [150, 0, 100, 80]).drawing(), {
    extra: `<button data-testid="snap" onClick={() => { nav.edit(plan => plan.image('photo', ${JSON.stringify(image)}, [0, 0, 100, 80])); void nav.toImage(); }}><text>Snap</text></button>`,
  });
  let asked = 0;
  screen.host.__lingxiaCanvasToImage = () => { asked += 1; return true; };
  // What the engine of a page has and that of a test has not.
  Object.assign(screen.host, { Blob, atob, TextEncoder, TextDecoder });
  screen.host.__lingxiaBitmapDecode = () => 1;
  const hidden = () => screen.queryAll(node => node.tag === 'canvas' && node.props.opacity === 0)[0];
  screen.press(screen.getByTestId('snap'));
  await screen.settle();
  assert.deepEqual([hidden(), asked], [undefined, 0]);
  screen.host.__lingxiaBitmapDone(1, { id: 7, width: 100, height: 80 });
  await screen.settle();
  drawn(screen);
  await screen.settle();
  assert.equal(asked, 1);
});

test('a kept text tool writes at every press', async () => {
  const source = await seeded();
  const screen = await open(source, broad);
  screen.press(screen.getByTestId('board-tool-keep'));
  screen.press(screen.getByTestId('board-tool-text'));
  for (const [i, words] of ['One', 'Two', 'Three'].entries()) {
    tap(screen, [200 + i * 150, 600]);
    await screen.settle();
    screen.type(screen.getByTestId('board-text'), words);
  }
  tap(screen, [900, 600]);
  await screen.settle();
  assert.deepEqual(alive(source).slice(5).map(({ originalText }) => originalText), ['One', 'Two', 'Three']);
  await source.close({ force: true });
});

test('a second press on the middle of an arrow opens its words', async () => {
  const source = await seeded();
  const screen = await open(source, broad);
  const middle = middleOf(screen, 'arrow');
  tap(screen, middle);
  await screen.settle();
  tap(screen, middle, 2);
  await screen.settle();
  screen.type(screen.getByTestId('board-text'), 'then');
  tap(screen, [100, 650]);
  await screen.settle();
  const [label] = alive(source).filter(({ containerId }) => containerId === 'arrow');
  assert.equal(label.originalText, 'then');
  assert.equal(byId(source.getState().drawing, 'arrow').points.length, 2);
  await source.close({ force: true });
});

test('an offline edit waits across a failed open until the app has access again', async () => {
  const source = await seeded();
  let channel;
  let revoked = false;
  const screen = await renderPage(
    linked => `import { useLocal, useView } from '@lingxia/view';
import { HuapingEditor } from ${JSON.stringify(`${linked}/src/HuapingEditor/HuapingEditor`)};
export function render() {
  const { actions } = useView();
  const shown = useLocal(true);
  return <page>
    <button data-testid="toggle" onClick={() => shown.set(!shown.value)}><text>Toggle</text></button>
    {shown.value && <HuapingEditor channel={actions.sync} drawingKey="flow" data-testid="board" className="grow" />}
  </page>;
}`,
    { env: broad, channels: { sync(params, next) {
      channel = next;
      if (revoked) next.close({ code: 'E_NOT_FOUND', message: 'lost access', data: { missing: 'access-revoked' } });
      else source.serve(params, next);
    } } },
  );
  await screen.settle();
  layBoard(screen, 'board', broad.viewport.width, broad.viewport.height);
  channel.close({ code: 'E_NETWORK', message: 'offline' });
  await screen.settle();
  screen.press(screen.getByTestId('board-tool-diamond'));
  drag(screen, [300, 450], [450, 540]);
  const reopen = async () => {
    for (let i = 0; i < 2; i++) {
      screen.press(screen.getByTestId('toggle'));
      await screen.settle();
    }
  };
  revoked = true;
  await reopen();
  assert.ok(screen.getByText("Can't access this file"));
  revoked = false;
  await reopen();
  assert.equal(alive(source).filter(element => element.type === 'diamond').length, 1);
  await source.close({ force: true });
});

for (const [what, elements, expected] of [
  ['goes on it under its new name', null, { drawn: 3, isTold: false }],
  ['is not put on another drawing, and that is said', plan => plan.shape('else', 'ellipse', [0, 0, 100, 60]), { drawn: 1, isTold: true }],
])
  test(`what was drawn without a connection on a drawing that is gone by then ${what}`, async () => {
    const make = plan => plan.shape('box', 'rectangle', [0, 0, 100, 60]);
    const store = new Map([['old', make], ['new', elements ?? make]].map(([key, plan]) => [key, serializeDrawing(plan(sketch()).drawing())]));
    const sources = createHuapingSources(key => (store.has(key) ? { remove: async () => void store.delete(key), load: async () => ({ text: store.get(key), version: '1' }), save: async () => ({ status: 'saved', version: '2' }) } : null));
    const channels = [];
    const screen = await renderPage(
      linked => `import { useLocal, useView } from '@lingxia/view';
import { HuapingEditor } from ${JSON.stringify(`${linked}/src/HuapingEditor/HuapingEditor`)};
export function render() {
  const { actions } = useView();
  const key = useLocal('old');
  return <page><button data-testid="rename" onClick={() => key.set('new')}><text>Rename</text></button><HuapingEditor channel={actions.sync} drawingKey={key.value} data-testid="board" className="grow" /></page>;
}`,
      { env: broad, channels: { sync: (params, channel) => { channels.push(channel); return sources.serve(params, channel); } } },
    );
    await screen.settle();
    layBoard(screen, 'board', broad.viewport.width, broad.viewport.height);
    channels.at(-1).close({ code: 'E_NETWORK', message: 'offline' });
    await screen.settle();
    screen.press(screen.getByTestId('board-tool-diamond'));
    drag(screen, [300, 450], [450, 540]);
    tap(screen, middleOf(screen, 'box'), 2);
    screen.type(screen.getByTestId('board-text'), 'Offline');
    screen.key(screen.getByTestId('board-text'), 'Escape');
    await sources.remove('old');
    screen.press(screen.getByTestId('rename'));
    await screen.settle();
    const source = await sources.open('new');
    if (expected.isTold) {
      screen.press(screen.getByTestId('board-words-left-copy'));
      assert.deepEqual(screen.clipboard.map(({ text }) => text), ['Offline']);
      screen.press(named(screen, 'Dismiss')[0]);
      await screen.settle();
    }
    assert.deepEqual({ drawn: alive(source).length, isTold: isThere(screen, 'board-problem') }, expected);
    await saved(screen, source);
    screen.requestLeave('back');
    await screen.settle();
    assert.equal(isThere(screen, 'board-leave'), false, 'nothing is left to wait for');
    await source.close({ force: true });
  });

for (const typed of ['Mine', ''])
  test(`words that came to a shape while it was typed on stay${typed ? ' beside those typed' : ', though the field was emptied'}`, async () => {
    const source = await seeded();
    const screen = await open(source, broad);
    tap(screen, middleOf(screen, 'login'), 2);
    await screen.settle();
    screen.type(screen.getByTestId('board-text'), typed);
    source.edit(plan => plan.setText('login', 'Theirs'));
    await screen.settle();
    screen.blur(screen.getByTestId('board-text'));
    await screen.settle();
    const words = alive(source).map(writtenIn);
    assert.deepEqual([words.includes('Theirs'), words.includes('Mine')], [true, typed !== '']);
    await source.close({ force: true });
  });

test('a picture of the board has the words that are being typed', async () => {
  const { screen } = await own(sketch().shape('box', 'rectangle', [0, 0, 180, 80], { text: 'Old' }).drawing(), {
    extra: '<button data-testid="snap" keepFocus onClick={() => void nav.toImage()}><text>Snap</text></button>',
  });
  tap(screen, middleOf(screen, 'box'), 2);
  await screen.settle();
  screen.type(screen.getByTestId('board-text'), 'New');
  screen.host.__lingxiaCanvasToImage = () => true;
  screen.press(screen.getByTestId('snap'));
  await screen.settle();
  const [canvas] = screen.queryAll(node => node.tag === 'canvas' && node.props.opacity === 0);
  screen.layout(canvas, { width: canvas.props.width, height: canvas.props.height });
  assert.ok(screen.host.__lingxiaTakeCanvas().flatMap(commands => commands[4]).includes('New'));
});

function withPictures(t) {
  setLx({
    media: { imageInfo: async () => ({ width: 400, height: 200, type: 'image/png' }) },
    fs: { file: path => ({ bytes: async () => new TextEncoder().encode(path), base64: async () => Buffer.from(path).toString('base64') }) },
  });
  t.after(() => setLx(undefined));
}

test('what is pasted or dropped goes in whole, or the board says that some of it did not', async t => {
  withPictures(t);
  const source = await seeded();
  const screen = await open(source);
  const keys = keysOf(screen);
  const file = i => ({ path: `lx://temp/${i}.png`, name: `${i}.png`, type: 'image/png', size: 10 });
  const count = type => alive(source).filter(element => element.type === type).length;
  const isTold = () => isThere(screen, 'board-problem');
  const settled = async () => { await new Promise(resolve => setTimeout(resolve, 100)); await screen.settle(); };
  const texts = count('text');

  keys.paste({ text: 'a.png', files: [file('a')] });
  await settled();
  assert.deepEqual([count('image'), count('text') - texts, isTold()], [1, 0, false], 'the name of a file is no text');
  keys.paste({ text: 'What it shows', files: [file('b')] });
  await settled();
  assert.deepEqual([count('image'), count('text') - texts, isTold()], [2, 1, false]);

  const [board] = screen.queryAll(node => Boolean(node.props?.onDrop));
  screen.drop(board, [file('c')], { omitted: true });
  await settled();
  assert.deepEqual([count('image'), isTold()], [3, true]);
  source.close();
});

test('a drawing pasted with something in it that cannot be read says so, and one with more pictures than go in at once', async t => {
  withPictures(t);
  for (const [clipboard, isAdded] of [
    [{ text: JSON.stringify({ type: 'excalidraw/clipboard', elements: [shape('new', 'rectangle', 0, 0), { id: 'odd', text: 'Of no type' }], files: {} }) }, ({ length }) => length === 6],
    [{ text: '', files: Array.from({ length: 21 }, (_, i) => ({ path: `lx://temp/${i}.png`, name: `${i}.png`, type: 'image/png', size: 10 })) }, all => all.filter(({ type }) => type === 'image').length === 20],
  ]) {
    const source = await seeded();
    const screen = await open(source);
    const keys = keysOf(screen);
    keys.paste(clipboard);
    for (let i = 0; i < 200 && !(isAdded(alive(source)) && isThere(screen, 'board-problem')); i++) {
      await new Promise(resolve => setTimeout(resolve, 20));
      await screen.settle();
    }
    assert.ok(isAdded(alive(source)));
    assert.ok(isThere(screen, 'board-problem'));
    await source.close();
  }
});

test('a file that can only be read from now on says so when that ends the stroke being drawn', async () => {
  let readOnly = false;
  const text = fileOf(flow().elements);
  const source = await seeded({ load: async () => ({ text, version: readOnly ? '2' : '1', readOnly }), save: async () => ({ status: 'saved', version: '3' }) });
  const screen = await open(source);
  screen.press(screen.getByTestId('board-tool-pen'));
  const send = (phase, x, y) => screen.pointer(surface(screen), { phase, x, y, pointerType: 'pen', pressure: 0.5, ...at });
  send('down', 100, 450);
  for (let i = 1; i < 30; i++) send('move', 100 + i * 5, 450 + (i % 9));
  readOnly = true;
  const refreshed = source.refresh();
  await screen.settle();
  await refreshed;
  await screen.settle();
  assert.equal(source.getState().readOnly, true);
  assert.equal(screen.queryAll(({ text }) => text === 'This drawing can only be read').length, 1);
  await source.close({ force: true });
});

test('Try again saves the words that are being typed too', async () => {
  let saved = null;
  let isOffline = true;
  const { source, screen } = await typing({ saveMode: 'manual', save: async ({ text }) => (isOffline ? { status: 'failed', error: 'offline' } : ((saved = text), { status: 'saved', version: '2' })) }, source => source.edit(plan => plan.move('login', 20, 0), { by: 'person' }));
  const failing = source.save();
  await screen.settle();
  assert.equal((await failing).status, 'failed');
  await screen.settle();
  screen.type(screen.getByTestId('board-text'), 'Long notes, all of them');
  isOffline = false;
  press(screen, 'Try again');
  await screen.settle();
  assert.match(saved, /Long notes, all of them/);
  assert.ok(!isThere(screen, 'board-text'));
  assert.equal(source.getState().saveStatus, 'saved');
  await source.close();
});

test('words typed while a copy is written keep the question open, and are in the next copy', async () => {
  const { change, ...options } = growing();
  let write;
  const copies = [];
  const source = await seeded({ ...options, saveAs: ({ text }) => new Promise(resolve => { copies.push(text); write = () => resolve({ status: 'saved' }); }) });
  const screen = await open(source, broad);
  source.edit(plan => plan.move('session', 20, 0), { by: 'person' });
  change();
  await source.refresh();
  await screen.settle();
  screen.press(screen.getByTestId('board-conflict-copy'));
  await screen.settle();
  tap(screen, middleOf(screen, 'login'), 2);
  await screen.settle();
  screen.type(screen.getByTestId('board-text'), 'Long notes');
  await screen.settle();
  write();
  await screen.settle();
  assert.equal(source.getState().saveStatus, 'conflict');
  assert.equal(screen.getByTestId('board-text').props.inputValue, 'Long notes');
  screen.press(screen.getByTestId('board-conflict-copy'));
  await screen.settle();
  write();
  await screen.settle();
  assert.match(copies[1], /Long notes/);
  assert.ok(alive(source).some(({ originalText }) => originalText === 'By a colleague'));
  await source.close();
});

test('words being typed go to their own drawing when the page shows another, and a source does not close on them', async () => {
  const sources = { a: await seeded({ key: 'a' }), b: await seeded({ key: 'b' }) };
  const screen = await renderPage(
    linked => `import { useLocal, useView } from '@lingxia/view';
import { HuapingEditor } from ${JSON.stringify(`${linked}/src/HuapingEditor/HuapingEditor`)};
export function render() {
  const { actions } = useView();
  const key = useLocal('a');
  return <page>
    <button data-testid="other" onClick={() => key.set('b')}><text>Other</text></button>
    <HuapingEditor channel={actions.syncDrawing} drawingKey={key.value} label="Flow" data-testid="board" className="grow" />
  </page>;
}`,
    { env: broad, channels: { syncDrawing: (params, channel) => sources[params.drawing].serve(params, channel) } },
  );
  await screen.settle();
  layBoard(screen, 'board', broad.viewport.width, broad.viewport.height);
  tap(screen, middleOf(screen, 'login'), 2);
  await screen.settle();
  screen.type(screen.getByTestId('board-text'), 'Long notes');
  await screen.settle();
  assert.equal((await sources.a.close()).status, 'failed');
  screen.press(screen.getByTestId('other'));
  await screen.settle();
  const words = key => alive(sources[key]).filter(({ type }) => type === 'text').map(({ originalText }) => originalText);
  assert.deepEqual([words('a').includes('Long notes'), words('b').includes('Long notes')], [true, false]);
  await sources.a.close({ force: true });
  await sources.b.close({ force: true });
});

test('a save asked for elsewhere has the words typed so far, and typing goes on', async () => {
  const saves = [];
  const { source, screen } = await typing({ save: async ({ text }) => { saves.push(text); return { status: 'saved', version: String(saves.length + 1) }; } });
  assert.equal(source.getState().unsaved, 'in-memory', 'before a word of it was sent');
  const saving = source.save();
  await screen.settle();
  assert.equal((await saving).status, 'saved');
  assert.match(saves[0], /Long notes/);
  assert.equal(screen.getByTestId('board-text').props.inputValue, 'Long notes');
  screen.type(screen.getByTestId('board-text'), 'Long notes, and more');
  await screen.settle();
  assert.equal(source.getState().unsaved, 'in-memory');
  screen.blur(screen.getByTestId('board-text'));
  await screen.settle();
  assert.deepEqual(alive(source).filter(({ type }) => type === 'text').map(({ originalText }) => originalText).sort(), ['Long notes, and more', 'Session']);
  await source.close({ force: true });
});

test('a drawing whose file is gone can be saved as a copy, and is not left without a question', async () => {
  let isStored = true;
  const copies = [];
  const file = { text: fileOf(flow().elements), version: '1' };
  const source = await seeded({ load: async () => (isStored ? file : null), save: async () => ({ status: 'missing' }), saveAs: async ({ text }) => { copies.push(text); return { status: 'saved' }; } });
  const screen = await open(source, broad);
  source.edit(plan => plan.move('login', 20, 0), { by: 'person' });
  isStored = false;
  await source.refresh();
  await screen.settle();
  screen.requestLeave('back');
  await screen.settle();
  press(screen, 'Save and leave');
  await screen.settle();
  assert.ok(!isThere(screen, 'board-leave') && isThere(screen, 'board-file-missing'), 'it stays, and says why');
  screen.press(screen.getByTestId('board-save-copy'));
  await screen.settle();
  assert.equal(copies.length, 1);
  assert.ok(isThere(screen, 'board-copied'));
  assert.equal(source.getState().missing, 'not-found', 'the copy is not the drawing');
  await source.close({ force: true });
});

/** A drawing that Logic saves by itself, over a line that a test holds up. */
async function slowBoard(options = {}) {
  const way = { isSlow: false, lines: new Set() };
  const kept = new Map();
  const storage = { get: async key => kept.get(key), set: async (key, value) => void kept.set(key, value), delete: async key => void kept.delete(key) };
  const file = { text: serializeDrawing(flow()), version: '1' };
  const sources = createHuapingSources(() => ({ storage, load: async () => ({ ...file }), save: async ({ text }) => Object.assign(file, { text, version: `${file.version}+`, status: 'saved' }), ...options }));
  const screen = await renderPage(
    linked => `import { useLocal, useView } from '@lingxia/view';
import { HuapingEditor } from ${JSON.stringify(`${linked}/src/HuapingEditor/HuapingEditor`)};
export function render() {
  const { actions } = useView();
  const isClosed = useLocal(false);
  return <page><button data-testid="close" onClick={() => isClosed.set(true)}><text>Close</text></button>{!isClosed.value && <HuapingEditor channel={actions.sync} drawingKey="k" data-testid="board" className="grow" />}</page>;
}`,
    { env: broad, channels: { sync: (params, channel) => sources.serve(params, slowly(channel, way)) } },
  );
  await screen.settle();
  layBoard(screen, 'board', broad.viewport.width, broad.viewport.height);
  return { screen, way, file, source: await sources.open('k'), hasLeft: () => screen.takeRequests().some(({ method }) => method === 'host.navigation.leave') };
}
const asks = screen => isThere(screen, 'board-leave');
const isOff = (screen, testId) => screen.getByTestId(testId).props.enabled === 0;

for (const [what, isHeard] of [['it came to Logic', false], ['Logic said that it has it', true]])
test(`a photo that was dropped goes in, and once, although the connection is lost before ${what}`, async t => {
  withPictures(t);
  const { screen, way, source } = await slowBoard();
  way.isSlow = !isHeard;
  way.drops = message => isHeard && message.t === 'has-pictures';
  for (let n = 0; n < 12; n++) {
    screen.press(screen.getByTestId('board-tool-ellipse'));
    drag(screen, [100 + n * 60, 450], [140 + n * 60, 500]);
    await screen.settle();
  }
  const [paper] = screen.queryAll(node => Boolean(node.props?.onDrop));
  screen.drop(paper, [{ path: 'lx://temp/photo.png', name: 'photo.png', type: 'image/png', size: 10 }], {});
  await screen.settle();
  for (const line of [...way.lines]) line.cut();
  Object.assign(way, { isSlow: false, drops: undefined });
  await screen.settle();
  press(screen, 'Connect again');
  await screen.settle();
  await new Promise(resolve => setTimeout(resolve, 100));
  await screen.settle();
  const count = type => alive(source).filter(element => element.type === type).length;
  assert.deepEqual([count('ellipse'), count('image')], [12, 1]);
  screen.press(screen.getByTestId('board-save'));
  await screen.settle();
  assert.ok(isOff(screen, 'board-save'), 'the page waits for nothing any more');
  await source.close({ force: true });
});

test('from the first key on a board is not saved, offers to save, and saves what is typed', async () => {
  const { screen, source, file } = await slowBoard();
  assert.ok(isOff(screen, 'board-save'));
  tap(screen, middleOf(screen, 'login'), 2);
  assert.ok(isOff(screen, 'board-save'), 'an open field alone is nothing');
  screen.type(screen.getByTestId('board-text'), 'S');
  assert.ok(!isOff(screen, 'board-save'));
  await screen.settle();
  assert.equal(source.getState().saveStatus, 'dirty');
  screen.press(screen.getByTestId('board-save'));
  await screen.settle();
  assert.equal(byId(JSON.parse(file.text), 'login-text').originalText, 'S');
  assert.ok(isOff(screen, 'board-save'));
});

for (const [when, isLate] of [['comes soon', false], ['does not come', true]])
  test(`leaving waits a moment for the answer to what was drawn, and ${isLate ? 'asks' : 'goes on by itself'} when it ${when}`, async () => {
    const { screen, way, hasLeft } = await slowBoard({ saveMode: 'auto' });
    way.isSlow = true;
    screen.press(screen.getByTestId('board-tool-diamond'));
    drag(screen, [300, 450], [450, 540]);
    await screen.settle();
    screen.requestLeave('back');
    await screen.settle();
    assert.deepEqual([asks(screen), hasLeft()], [false, false]);
    if (isLate) screen.advance(500);
    else for (const line of way.lines) line.release();
    let isGone = false;
    // The device is told half a second after what was drawn.
    for (let i = 0; i < 100 && !isGone && !asks(screen); i++) {
      await new Promise(resolve => setTimeout(resolve, 10));
      await screen.settle();
      isGone = hasLeft();
    }
    assert.deepEqual([asks(screen), isGone], [isLate, !isLate]);
  });

test('a save that words hold up says so, and goes on without them when the person wants that', async () => {
  const { screen, source, file } = await slowBoard();
  source.apply([{ op: 'background', color: '#fffce8' }]);
  await screen.settle();
  const { timeout } = AbortSignal;
  AbortSignal.timeout = () => timeout.call(AbortSignal, 5);
  try {
    const other = { closed: new Promise(() => {}), sent: [], send(message) { this.sent.push(message); }, onData(handler) { this.say = handler; return () => {}; }, close() {} };
    source.serve({ role: 'editor' }, other);
    other.say({ t: 'typing', isOn: true });
    screen.press(screen.getByTestId('board-save'));
    await new Promise(resolve => setTimeout(resolve, 40));
    await screen.settle();
    assert.equal(file.version, '1');
    screen.press(screen.getByTestId('board-without-words'));
    await new Promise(resolve => setTimeout(resolve, 40));
    await screen.settle();
    assert.equal(JSON.parse(file.text).appState.viewBackgroundColor, '#fffce8');
    assert.ok(!isThere(screen, 'board-without-words'));
  } finally {
    AbortSignal.timeout = timeout;
  }
});

test('what Logic took is not called saved before Logic says so', async () => {
  const { screen, way, source } = await slowBoard();
  way.drops = ({ t }) => t === 'state';
  screen.press(screen.getByTestId('board-tool-diamond'));
  drag(screen, [300, 450], [450, 540]);
  await screen.settle();
  assert.equal(source.getState().saveStatus, 'dirty');
  assert.ok(!isOff(screen, 'board-save'));
});

test('that a field holds words goes ahead of all that waits, and stays true while another is typed in', async () => {
  const { screen, way } = await slowBoard();
  Object.assign(way, { isSlow: true, heard: [] });
  // More than goes at once without an answer.
  tap(screen, middleOf(screen, 'login'));
  for (let i = 0; i < 40; i++) screen.command('Mod+D');
  const said = () => way.heard.filter(({ t }) => t === 'typing').map(({ isOn }) => isOn);
  const type = id => {
    tap(screen, middleOf(screen, id), 2);
    screen.type(screen.getByTestId('board-text'), 'Words');
  };
  type('session');
  assert.deepEqual(said(), [true]);
  screen.key(screen.getByTestId('board-text'), 'Escape');
  type('login');
  for (const line of way.lines) line.release();
  way.isSlow = false;
  await screen.settle();
  assert.ok(said().length > 2 && said().every(Boolean), String(said()));
});

test('words that Logic refuses, as the drawing can only be read by then, are there to be copied', async () => {
  const { screen, way, file, source } = await slowBoard();
  way.isSlow = true;
  tap(screen, middleOf(screen, 'login'), 2);
  screen.type(screen.getByTestId('board-text'), 'Too late');
  screen.key(screen.getByTestId('board-text'), 'Escape');
  await screen.settle();
  file.readOnly = true;
  await source.refresh();
  for (const line of way.lines) line.release();
  await screen.settle();
  assert.equal(byId(source.getState().drawing, 'login-text').originalText, 'Login');
  screen.press(screen.getByTestId('board-words-left-copy'));
  assert.deepEqual(screen.clipboard.map(({ text }) => text), ['Too late']);
});

/** An arrow key held down for longer than the board can follow: its last steps still wait. */
async function holdArrow(screen) {
  tap(screen, middleOf(screen, 'login'));
  await screen.settle();
  const from = screen.now - 60_000;
  for (let i = 0; i < 4; i++) {
    screen.rerender({ now: from + i * 30 });
    screen.key(screen.getByTestId('board-keys'), 'ArrowDown');
  }
}
const count = drawing => drawing.elements.filter(({ isDeleted }) => !isDeleted).length;
for (const [what, begin, isDone] of [
  ['a line made click by click', screen => {
    screen.press(screen.getByTestId('board-tool-line'));
    tap(screen, [300, 450]);
    tap(screen, [420, 520]);
  }, (now, was) => count(now) === count(was) + 1],
  ['a stroke of the pen', screen => {
    screen.press(screen.getByTestId('board-tool-pen'));
    const send = (phase, x, y) => screen.pointer(screen.getByTestId('board-surface'), { phase, x, y, pointerType: 'mouse', width: broad.viewport.width, height: broad.viewport.height });
    send('down', 300, 450);
    for (let i = 1; i < 9; i++) send('move', 300 + i * 9, 450 + i * 5);
  }, (now, was) => count(now) === count(was) + 1],
  ['the last step of a held arrow key', holdArrow, (now, was) => byId(now, 'login').y === byId(was, 'login').y + 4],
])
  test(`${what} is there when the board goes away before it was finished`, async () => {
    const { screen, source } = await slowBoard();
    const was = source.getState().drawing;
    await begin(screen);
    assert.ok(!isDone(source.getState().drawing, was));
    screen.press(screen.getByTestId('close'));
    await screen.settle();
    assert.ok(isDone(source.getState().drawing, was));
  });

test('a line made click by click is unsaved like words in a field, and Save here or elsewhere takes it in', async () => {
  const { screen, source, file } = await slowBoard();
  const lines = () => JSON.parse(file.text).elements.filter(({ type }) => type === 'line').length;
  const stands = () => [source.getState().saveStatus, source.getState().unsaved, isOff(screen, 'board-save')];
  for (const [i, save] of [() => screen.press(screen.getByTestId('board-save')), () => saved(screen, source)].entries()) {
    screen.press(screen.getByTestId('board-tool-line'));
    tap(screen, [300, 450]);
    tap(screen, [420, 520 + i * 40]);
    await screen.settle();
    assert.deepEqual(stands(), ['dirty', 'in-memory', false]);
    await save();
    await screen.settle();
    assert.equal(lines(), i + 1);
    assert.deepEqual(stands(), ['saved', 'none', true]);
  }
});

test('a save elsewhere has the last steps of a held arrow key', async () => {
  const { screen, source, file } = await slowBoard();
  const { y } = byId(source.getState().drawing, 'login');
  await holdArrow(screen);
  assert.equal((await saved(screen, source)).status, 'saved');
  assert.equal(byId(JSON.parse(file.text), 'login').y, y + 4);
});
