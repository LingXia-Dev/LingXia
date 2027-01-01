// What hands do on the board: keys, a pen, the clipboard, and the page's own buttons.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { layBoard, renderPage } from '../testing/harness.mjs';
import { createHuapingSource } from '../source/source.ts';
import { byId, flow, shape } from '../testing/make.mjs';
import { alive, at, broad, drag, fileOf, fromMenu, keysOf, middleOf, open, press, seeded, surface, tap, wide } from '../testing/board.mjs';

const settled = () => new Promise(resolve => setTimeout(resolve, 120));
const isOn = (screen, tool) => screen.getByTestId(`board-tool-${tool}`).props.background === 'accent-soft';
const drawingOf = source => source.getState().drawing;
const picked = source => [...source.getState().selectedIds];
const send = (screen, phase, [x, y], more = {}) => screen.pointer(surface(screen), { phase, x, y, pointerType: 'mouse', ...at, ...more });

test('letters typed faster than the board answers all count, and a sentence picks no tool', async () => {
  const source = await seeded();
  const screen = await open(source);
  const keys = keysOf(screen);
  keys.letter('ro');
  await screen.settle();
  assert.ok(isOn(screen, 'ellipse'), 'both letters counted, in turn');
  keys.letter('a whole sentence');
  await screen.settle();
  assert.ok(isOn(screen, 'ellipse'), 'what is dictated is not a hand on the letters');
  source.close();
});

test('with nothing selected the arrows move the paper and Select all selects', async () => {
  const source = await seeded();
  const screen = await open(source);
  const keys = keysOf(screen);
  const [x] = middleOf(screen, 'login');
  keys.press('ArrowRight');
  assert.ok(middleOf(screen, 'login')[0] < x);
  keys.press('ArrowLeft');
  assert.equal(Math.round(middleOf(screen, 'login')[0]), Math.round(x));
  keys.selectAll();
  await screen.settle();
  assert.equal(picked(source).length, 3);
  source.close();
});

test('the keyboard is with the board from the start, and stays after a button', async () => {
  const source = await seeded();
  const screen = await open(source);
  assert.ok(screen.getByTestId('board-keys').props.autoFocus);
  assert.equal(screen.getByTestId('board-undo').props.keepFocus, 1);
  source.close();
});

test('a deleted selection does not replace what was copied', async () => {
  const source = await seeded();
  const screen = await open(source);
  const keys = keysOf(screen);
  tap(screen, middleOf(screen, 'login'));
  keys.copy();
  tap(screen, middleOf(screen, 'session'));
  keys.press('Delete');
  await screen.settle();
  assert.equal(screen.clipboard.length, 1);
  assert.deepEqual(JSON.parse(screen.clipboard[0].text).elements.map(({ id }) => id), ['login', 'login-text']);
  assert.ok(!alive(source).some(({ id }) => id === 'session'));
  source.close();
});

test('a large selection of Chinese words is copied, cut and pasted on the board', async () => {
  const words = '画'.repeat(400);
  const many = Array.from({ length: 60 }, (_, i) => ({ id: `t${i}`, type: 'text', x: (i % 10) * 150, y: Math.floor(i / 10) * 90, width: 140, height: 25, text: words, originalText: words, fontSize: 20, fontFamily: 5, version: 1 }));
  const source = await seeded({ load: async () => ({ text: fileOf(many), version: '1' }) });
  const screen = await open(source);
  const keys = keysOf(screen);
  keys.selectAll();
  await screen.settle();
  assert.equal(picked(source).length, 60);
  keys.copy();
  const [{ text: handed }] = screen.clipboard;
  keys.press('Backspace');
  await screen.settle();
  assert.equal(alive(source).length, 0);
  keys.paste({ text: handed });
  await screen.settle();
  assert.equal(alive(source).length, 60);
  source.close();
});

test('Tab adds the next shape of a diagram with its words open, again from there, and Shift+Tab goes back', async () => {
  const source = await seeded({ load: async () => ({ text: fileOf([shape('one', 'rectangle', 0, 0, 120, 60)]), version: '1' }) });
  const screen = await open(source);
  const keys = keysOf(screen);
  tap(screen, middleOf(screen, 'one').map((value, i) => value - (i ? 0 : 60)));
  await screen.settle();
  assert.deepEqual(picked(source), ['one']);
  keys.press('Tab');
  screen.type(screen.getByTestId('board-text'), 'Two');
  screen.key(screen.getByTestId('board-text'), 'Tab');
  screen.type(screen.getByTestId('board-text'), 'Three');
  screen.key(screen.getByTestId('board-text'), 'Shift+Tab');
  await screen.settle();
  const all = alive(source);
  const label = text => all.find(element => element.type === 'text' && element.originalText === text).containerId;
  const arrows = all.filter(({ type }) => type === 'arrow').map(({ startBinding, endBinding }) => [startBinding.elementId, endBinding.elementId]);
  assert.deepEqual(arrows, [['one', label('Two')], [label('Two'), label('Three')]]);
  assert.deepEqual(picked(source), [label('Two')]);
  source.close();
});

test('a keyboard beside a touch screen works once it shows itself', async () => {
  const source = await seeded();
  const screen = await open(source, { ...wide, pointer: 'coarse' });
  const there = () => screen.queryAll(node => node.testId === 'board-keys').length;
  assert.equal(there(), 0, 'a field would bring the keyboard on the screen up');
  screen.command('3');
  await screen.settle();
  assert.equal(there(), 1);
  source.close();
});

const pen = { pointerType: 'pen', pressure: 0.5 };
const pinch = (screen, phase, timeStamp, more = {}) => screen.pinch(surface(screen), { phase, timeStamp, x: 300, y: 300, source: 'touch', ...at, ...more });

test('a finger pans between pen clicks without adding a point to the line', async () => {
  const source = await seeded();
  const screen = await open(source, { ...wide, pointer: 'coarse' });
  screen.press(screen.getByTestId('board-tool-line'));
  tap(screen, [300, 560], 1, pen);
  tap(screen, [380, 600], 1, pen);
  await screen.settle();
  const [x, y] = middleOf(screen, 'login');
  drag(screen, [600, 560], [640, 560], { pointerType: 'touch' });
  await screen.settle();
  assert.deepEqual(middleOf(screen, 'login'), [x + 40, y]);
  tap(screen, [500, 560], 1, pen);
  screen.press(screen.getByTestId('board-tool-select'));
  await screen.settle();
  assert.deepEqual(alive(source).at(-1).points, [[0, 0], [80, 40], [160, 0]]);
  source.close();
});

test('right after a pen stroke two fingers move and zoom the paper at once and without a jump, and a hand at rest does not', async () => {
  const source = await seeded();
  const screen = await open(source, { ...wide, pointer: 'coarse' });
  screen.press(screen.getByTestId('board-tool-pen'));
  drag(screen, [200, 500], [320, 560], { ...pen, timeStamp: 1200 });
  await screen.settle();
  const [x, y] = middleOf(screen, 'login');
  const percent = () => Number(/(\d+)%$/.exec(screen.getByTestId('board-zoom-level').props.ariaLabel)[1]);
  const before = percent();
  send(screen, 'down', [500, 600], { pointerType: 'touch', timeStamp: 1230 });
  send(screen, 'cancel', [500, 600], { pointerType: 'touch', timeStamp: 1240 });
  pinch(screen, 'start', 1240);
  for (let i = 0; i < 6; i++) pinch(screen, 'move', 1250 + i * 10, { scale: i % 2 ? 1.01 : 1 / 1.01, panX: i % 2 ? 2 : -2, panY: 1 });
  pinch(screen, 'end', 1310);
  await screen.settle();
  assert.deepEqual(middleOf(screen, 'login'), [x, y]);
  assert.equal(alive(source).at(-1).type, 'freedraw');

  pinch(screen, 'start', 1400);
  let last = x;
  for (let i = 1; i <= 6; i++) {
    pinch(screen, 'move', 1400 + i * 16, { panX: 6 });
    const [now] = middleOf(screen, 'login');
    assert.ok(now - last <= 6.01, `a step of 6 moves it by ${now - last}`);
    last = now;
  }
  assert.ok(last - x >= 6 * 4, `36 px of the fingers are ${last - x} of the paper`);
  pinch(screen, 'end', 1500);
  pinch(screen, 'start', 1550);
  for (let i = 1; i <= 5; i++) pinch(screen, 'move', 1550 + i * 16, { scale: 1.05 });
  pinch(screen, 'end', 1640);
  await screen.settle();
  assert.ok(percent() / before > 1.2);
  source.close();
});

for (const tool of ['line', 'brush']) test('a press of the pen with the ' + tool + ' counts though the system takes the pen away', async () => {
  const source = await seeded();
  source.edit(plan => plan.style('login', { strokeColor: '#e03131' }));
  const screen = await open(source, { ...broad, pointer: 'coarse' });
  if (tool === 'line') {
    screen.press(screen.getByTestId('board-tool-line'));
    tap(screen, [300, 560], 1, pen);
  } else {
    tap(screen, middleOf(screen, 'login'), 1, pen);
    await screen.settle();
    screen.press(screen.getByTestId('board-selection-brush'));
  }
  await screen.settle();
  const before = middleOf(screen, 'session');
  const point = tool === 'line' ? [380, 600] : before;
  send(screen, 'down', point, { ...pen, timeStamp: 5000 });
  send(screen, 'cancel', point, { ...pen, timeStamp: 5030 });
  await screen.settle();
  assert.deepEqual(middleOf(screen, 'session'), before);
  if (tool === 'line') {
    screen.press(screen.getByTestId('board-tool-select'));
    await screen.settle();
    assert.deepEqual(alive(source).at(-1).points, [[0, 0], [80, 40]]);
  } else assert.equal(byId(drawingOf(source), 'session').strokeColor, '#e03131');
  source.close();
});

test('a stroke the system takes over is kept as far as it came, and the first finger of a pinch leaves none', async () => {
  for (const [points, isKept] of [[40, true], [3, false]]) {
    const source = await seeded();
    const screen = await open(source, { ...wide, pointer: 'coarse' });
    screen.press(screen.getByTestId('board-tool-pen'));
    const count = alive(source).length;
    send(screen, 'down', [200, 500], { pointerType: 'touch' });
    for (let i = 1; i < points; i++) send(screen, 'move', [200 + i * 4, 500 + (i % 7) * 3], { pointerType: 'touch' });
    send(screen, 'cancel', [200 + points * 4, 500], { pointerType: 'touch' });
    await screen.settle();
    assert.equal(alive(source).length, count + (isKept ? 1 : 0), `${points} points`);
    if (isKept) assert.equal(alive(source).at(-1).points.length, points);
    source.close();
  }
});

test('what a hand is still at when the board goes away is kept as far as it came', async () => {
  for (const tool of ['pen', 'rectangle', 'arrow', 'line', 'select']) {
    const source = await seeded();
    const screen = await renderPage(linked => `import { useLocal, useView } from '@lingxia/view';
import { HuapingEditor } from ${JSON.stringify(`${linked}/src/HuapingEditor/HuapingEditor`)};
export function render() {
  const { actions } = useView();
  const isClosed = useLocal(false);
  return <page><button data-testid="close" onClick={() => isClosed.set(true)}><text>Close</text></button>{!isClosed.value && <HuapingEditor channel={actions.sync} drawingKey="k" data-testid="board" className="grow" />}</page>;
}
`, { env: broad, channels: { sync: (params, channel) => source.serve(params, channel) } });
    await screen.settle();
    layBoard(screen, 'board', broad.viewport.width, broad.viewport.height);
    await screen.settle();
    screen.press(screen.getByTestId(`board-tool-${tool}`));
    await screen.settle();
    const [count, { x: was }] = [alive(source).length, byId(drawingOf(source), 'login')];
    const [x, y] = tool === 'select' ? middleOf(screen, 'login') : [300, 450];
    if (tool === 'select') { tap(screen, [x, y]); await screen.settle(); }
    send(screen, 'down', [x, y]);
    for (let i = 1; i <= 8; i++) send(screen, 'move', [x + i * 15, y + i * 8]);
    press(screen, 'Close');
    await screen.settle();
    if (tool === 'select') assert.equal(byId(drawingOf(source), 'login').x, was + 120, 'a move');
    else assert.equal(alive(source).length, count + 1, tool);
    source.close();
  }
});

test('a picture that comes late does not take over what the person is doing by then', async () => {
  let give;
  const source = await seeded({ pickImage: () => new Promise(resolve => (give = resolve)) });
  const screen = await open(source);
  screen.press(screen.getByTestId('board-tool-image'));
  await screen.settle();
  const [x, y] = middleOf(screen, 'login');
  const { x: was } = byId(drawingOf(source), 'login');
  send(screen, 'down', [x, y]);
  send(screen, 'move', [x + 30, y + 30]);
  give({ id: 'f1', dataUrl: 'data:image/png;base64,iVBORw0KGgo=', mimeType: 'image/png', width: 100, height: 60 });
  await settled();
  await screen.settle();
  send(screen, 'move', [x + 60, y + 60]);
  send(screen, 'up', [x + 60, y + 60], { taps: 0 });
  await screen.settle();
  assert.ok(byId(drawingOf(source), 'login').x > was);
  const image = alive(source).find(({ type }) => type === 'image');
  assert.ok(image, 'the picture is there');
  assert.deepEqual(picked(source), ['login']);
  source.close();
});

test('the menu pastes what another app copied, and long prose wraps', async () => {
  const kept = globalThis.lx;
  const prose = 'Every order is checked twice before it leaves the house. '.repeat(12).trim();
  globalThis.lx = { ...kept, clipboard: { readText: async () => ({ status: 'ok', text: prose }) } };
  try {
    const source = await seeded();
    const screen = await open(source);
    await fromMenu(screen, [300, 500], 'paste');
    await settled();
    await screen.settle();
    const made = alive(source).at(-1);
    assert.equal(made.originalText, prose);
    assert.ok(made.autoResize === false && made.text.includes('\n') && made.width <= 1000);
    source.close();
  } finally {
    globalThis.lx = kept;
  }
});

const pageOf = (props, buttons) => linked => `import { useLocal } from '@lingxia/view';
import { sketch } from ${JSON.stringify(`${linked}/src/schema/index`)};
import { HuapingEditor, useHuapingNav } from ${JSON.stringify(`${linked}/src/HuapingEditor/HuapingEditor`)};
const plan = sketch().shape('near', 'rectangle', [0, 0, 100, 60], { text: 'Near' }).shape('far', 'rectangle', [300, 0, 100, 60], { text: 'Far' }).drawing();
export function render() {
  const nav = useHuapingNav();
  const said = useLocal('');
  const last = useLocal('');
  return <page>
    <text data-testid="said">{JSON.stringify([nav.state.style.strokeColor, nav.state.canUndo, nav.state.canRedo, said.value])}</text>
    ${buttons}
    <HuapingEditor defaultDrawing={plan} nav={nav} ${props} onChange={drawing => last.set(JSON.stringify(drawing.elements.map(({ id, x, strokeColor }) => [id, Math.round(x), strokeColor])))} data-testid="board" className="grow" />
    <text data-testid="last">{last.value}</text>
  </page>;
}
`;

test('the page sets a label color for the selection and the next shape', async () => {
  const screen = await renderPage(pageOf('defaultStyle={{ textColor: "#123456" }}', `
    <text data-testid="ink">{nav.state.style.textColor}</text>
    <button data-testid="color" onClick={() => { nav.select('near'); nav.setStyle({ textColor: '#ff0000', strokeColor: '#0000ff' }); }}><text>Color</text></button>
    <button data-testid="align" onClick={() => nav.edit(plan => plan.align(['near', 'far'], 'left'))}><text>Align</text></button>
  `), { env: wide });
  layBoard(screen, 'board', at.width, at.height);
  await screen.settle();
  assert.equal(screen.getByTestId('ink').text, '#123456');
  screen.press(screen.getByTestId('color'));
  await screen.settle();
  assert.equal(screen.getByTestId('ink').text, '#ff0000');
  screen.press(screen.getByTestId('align'));
  await screen.settle();
  const last = JSON.parse(screen.getByTestId('last').text);
  assert.deepEqual(last.find(([id]) => id === 'near'), ['near', 0, '#0000ff']);
  assert.equal(last.find(([id]) => id === 'near-text')[2], '#ff0000');
  assert.equal(last.find(([id]) => id === 'far')[1], 0);
});

test('a page without the tool bar styles, edits, undoes and takes a picture from its own buttons', async () => {
  const button = (id, run) => `<button data-testid="${id}" onClick={() => { ${run} }}><text>${id}</text></button>`;
  const screen = await renderPage(
    pageOf('hasToolbar={false} hasUndo={false} hasZoomBar={false}', [
      button('red', `nav.select('near'); nav.setStyle({ strokeColor: '#e03131' });`),
      button('move', `nav.edit(plan => plan.move('far', 40, 0));`),
      button('gone', `nav.edit(plan => plan.move('nobody', 40, 0));`),
      button('undo', 'nav.undo();'),
      button('png', `nav.toImage({ scale: 2, ids: ['near'] }).then(path => said.set(path), error => said.set(String(error)));`),
    ].join('\n')),
    { env: wide },
  );
  layBoard(screen, 'board', at.width, at.height);
  const said = () => JSON.parse(screen.getByTestId('said').props.text ?? screen.getByTestId('said').text);
  const last = id => JSON.parse(screen.getByTestId('last').props.text ?? screen.getByTestId('last').text).find(([own]) => own === id);
  const go = async id => { screen.press(screen.getByTestId(id)); await screen.settle(); };
  assert.equal(screen.queryAll(node => node.testId === 'board-undo' || node.testId === 'board-tool').length, 0);
  await go('red');
  assert.equal(last('near')[2], '#e03131');
  assert.deepEqual(said().slice(0, 3), ['#e03131', true, false]);
  await go('move');
  assert.equal(last('far')[1], 340);
  await go('gone');
  assert.equal(last('far')[1], 340);
  assert.ok(screen.getByTestId('board-problem'));
  await go('undo');
  assert.equal(last('far')[1], 300);
  assert.deepEqual(said().slice(1, 3), [true, true]);

  const asked = [];
  screen.host.__lingxiaCanvasToImage = (...args) => { asked.push(args); return true; };
  await go('png');
  const canvas = () => screen.queryAll(node => node.tag === 'canvas' && node.props.opacity === 0);
  const [{ props }] = canvas();
  assert.ok(props.width > 100 && props.width < 200, 'only what was asked for is in it');
  screen.layout(canvas()[0], { width: props.width, height: props.height });
  screen.host.__lingxiaTakeCanvas();
  await screen.settle();
  assert.equal(asked.length, 1);
  assert.equal(asked[0][2], 2);
});

test('a page shows a box of the drawing at a zoom of its own, and a recipe that waits is refused', async () => {
  const button = (id, run) => `<button data-testid="${id}" onClick={() => { ${run} }}><text>${id}</text></button>`;
  const screen = await renderPage(
    pageOf('hasToolbar={false} hasZoomBar={false}', [
      '<text data-testid="zoom">{String(Math.round(nav.state.zoom * 100))}</text>',
      button('box', 'nav.show({ x: 300, y: 0, width: 100, height: 60 }); nav.setZoom(2);'),
      button('late', `nav.edit(async plan => { plan.move('far', 40, 0); });`),
    ].join('\n')),
    { env: wide },
  );
  layBoard(screen, 'board', at.width, at.height);
  const go = async id => { screen.press(screen.getByTestId(id)); await screen.settle(); };
  await go('box');
  assert.equal(screen.getByTestId('zoom').text, '200');
  const lines = [];
  const { error } = console;
  console.error = (...words) => { lines.push(words.map(String).join(' ')); };
  try { await go('late'); } finally { console.error = error; }
  assert.match(lines.join(), /nav\.edit failed .*cannot wait/);
  assert.equal(screen.getByTestId('last').text ?? '', '');
});

test('a page is told what the board shows: the zoom of a drawing that is fitted, also after an edit, and the width of the pen', async () => {
  const button = (id, run) => `<button data-testid="${id}" onClick={() => { ${run} }}><text>${id}</text></button>`;
  const screen = await renderPage(
    pageOf('tools={["pen", "arrow"]}', [
      '<text data-testid="state">{JSON.stringify([Math.round(nav.state.zoom * 100), nav.state.tool, nav.state.style.strokeWidth])}</text>',
      button('pen', `nav.setTool('pen'); nav.setStyle({ strokeWidth: 8 });`),
      button('arrow', `nav.setTool('arrow');`),
      button('grow', `nav.edit(plan => plan.move('far', 4000, 0));`),
      button('frame', `nav.setTool('frame');`),
    ].join('\n')),
    { env: wide },
  );
  layBoard(screen, 'board', 200, at.height);
  const state = () => JSON.parse(screen.getByTestId('state').text);
  const shown = () => Number.parseInt(screen.getByTestId('board-zoom-level').props.ariaLabel.match(/(\d+)%$/)[1], 10);
  const go = async id => { screen.press(screen.getByTestId(id)); await screen.settle(); };
  await screen.settle();
  assert.ok(state()[0] < 60);
  assert.deepEqual(state(), [shown(), 'select', 2]);
  await go('pen');
  assert.deepEqual(state().slice(1), ['pen', 8]);
  await go('arrow');
  assert.deepEqual(state().slice(1), ['arrow', 2]);
  const { error } = console;
  const lines = [];
  console.error = (...words) => { lines.push(words.map(String).join(' ')); };
  try { await go('frame'); } finally { console.error = error; }
  assert.equal(state()[1], 'arrow');
  assert.match(lines.join(), /"frame" is not among/);
  await go('grow');
  assert.equal(state()[0], shown());
});

test('a page is told the zoom again when others make a fitted drawing larger, and when the board gets another size', async () => {
  const source = await seeded();
  const screen = await renderPage(
    linked => `import { useView } from '@lingxia/view';
import { HuapingEditor, useHuapingNav } from ${JSON.stringify(`${linked}/src/HuapingEditor/HuapingEditor`)};
export function render() {
  const { actions } = useView();
  const nav = useHuapingNav();
  return <page><text data-testid="zoom">{String(Math.round(nav.state.zoom * 100))}</text><HuapingEditor channel={actions.syncDrawing} drawingKey="flow" nav={nav} data-testid="board" className="grow" /></page>;
}
`,
    { env: wide, channels: { syncDrawing: (params, channel) => source.serve(params, channel) } },
  );
  await screen.settle();
  const seen = [];
  const look = async () => {
    await screen.settle();
    seen.push(Number(screen.getByTestId('zoom').text));
    assert.equal(`${seen.at(-1)}%`, screen.getByTestId('board-zoom-level').props.ariaLabel.match(/\d+%$/)[0]);
  };
  layBoard(screen, 'board', at.width, at.height);
  await look();
  source.edit(plan => plan.shape('far', 'ellipse', [6000, 0, 90, 90]));
  await look();
  layBoard(screen, 'board', 600, at.height);
  await look();
  assert.ok(seen[0] > seen[1] && seen[1] > seen[2], seen.join());
  await source.close({ force: true });
});

test('a drawing that is one button opens it, and takes no gesture', async () => {
  const screen = await renderPage(
    linked => `import { useLocal } from '@lingxia/view';
import { sketch } from ${JSON.stringify(`${linked}/src/schema/index`)};
import { HuapingView } from ${JSON.stringify(`${linked}/src/HuapingView/HuapingView`)};
const plan = sketch().shape('near', 'rectangle', [0, 0, 100, 60], { text: 'Near' }).drawing();
export function render() {
  const opened = useLocal(0);
  return <page><text data-testid="opened">{String(opened.value)}</text><HuapingView drawing={plan} label="Checkout" onClick={() => opened.set(opened.value + 1)} data-testid="thumb" className="h-40" /></page>;
}
`,
    { env: wide },
  );
  const thumb = screen.getByTestId('thumb');
  assert.equal(thumb.tag, 'button');
  assert.equal(thumb.props.ariaLabel, 'Checkout');
  screen.press(thumb);
  assert.ok(screen.getByText('1'));
  assert.equal(screen.queryAll(node => node.props.onPointer || node.props.onPinch || node.props.onWheel).length, 0);
});

test('a page with a style panel of its own follows the selection and turns right angles off again', async () => {
  const button = (id, run) => `<button data-testid="${id}" onClick={() => { ${run} }}><text>${id}</text></button>`;
  const screen = await renderPage(
    pageOf('hasStylePanel={false}', [
      '<text data-testid="picked">{nav.state.selected.map(({ id, strokeColor }) => id + strokeColor).join()}</text>',
      '<text data-testid="kind">{String(nav.state.style.elbowed)}</text>',
      button('near', `nav.select('near'); nav.setStyle({ strokeColor: '#e03131' });`),
      button('elbow', 'nav.setStyle({ elbowed: true });'),
      button('straight', 'nav.setStyle({ elbowed: false });'),
      button('wrong', `nav.setStyle({ strokeColor: 'blu', opacity: 50 });`),
    ].join('\n')),
    { env: { ...wide, viewport: { width: 1280, height: 700 } } },
  );
  layBoard(screen, 'board', 1280, 700);
  const words = id => screen.getByTestId(id).props.text ?? screen.getByTestId(id).text;
  const go = async id => { screen.press(screen.getByTestId(id)); await screen.settle(); };
  await go('near');
  assert.equal(words('picked'), 'near#e03131');
  assert.equal(screen.queryAll(node => String(node.testId).startsWith('board-style')).length, 0);
  await go('elbow');
  assert.equal(words('kind'), 'true');
  await go('straight');
  assert.equal(words('kind'), 'false');
  await go('wrong');
  assert.equal(words('picked'), 'near#e03131', 'a color nobody can draw is left out');
});

test('words being typed are handed to the page when it takes the editor away', async () => {
  const screen = await renderPage(
    linked => `import { useLocal } from '@lingxia/view';
import { sketch } from ${JSON.stringify(`${linked}/src/schema`)};
import { HuapingEditor } from ${JSON.stringify(`${linked}/src/HuapingEditor/HuapingEditor`)};
const plan = sketch().shape('near', 'rectangle', [0, 0, 100, 60], { text: 'Near' }).drawing();
export function render() {
  const isOpen = useLocal(true);
  const last = useLocal('');
  return <page>
    <button data-testid="close" onClick={() => isOpen.set(false)}><text>Close</text></button>
    <text data-testid="last">{last.value}</text>
    {isOpen.value && <HuapingEditor defaultDrawing={plan} onChange={drawing => last.set(drawing.elements.map(element => (element.type === 'text' ? element.originalText : '')).join(''))} data-testid="board" className="grow" />}
  </page>;
}
`,
    { env: wide },
  );
  layBoard(screen, 'board', at.width, at.height);
  tap(screen, middleOf(screen, 'near'), 2);
  screen.type(screen.getByTestId('board-text'), 'Nearby');
  screen.press(screen.getByTestId('close'));
  await screen.settle();
  assert.equal(screen.getByTestId('last').props.text ?? screen.getByTestId('last').text, 'Nearby');
});

test('the command search includes app rows only on an editable board', async () => {
  for (const readOnly of [false, true]) {
    const screen = await renderPage(pageOf(`readOnly={${readOnly}} elementMenu={() => [{ id: 'task', label: 'Make a task', onClick: () => said.set('task') }]}`, ''), { env: wide });
    layBoard(screen, 'board', at.width, at.height);
    screen.command('Mod+/');
    await screen.settle();
    screen.type(screen.getByTestId('board-commands-search'), 'Make a task');
    await screen.settle();
    assert.equal(screen.queryAll(node => node.text === 'Make a task').length, readOnly ? 0 : 1);
  }
});

test('the app adds rows of its own to the menu of what is selected', async () => {
  const screen = await renderPage(
    pageOf(`elementMenu={selected => (selected.length ? [{ id: 'task', label: 'Make a task', onClick: () => said.set(selected.map(({ id }) => id).join()) }] : [])}`, ''),
    { env: wide },
  );
  layBoard(screen, 'board', at.width, at.height);
  tap(screen, middleOf(screen, 'near'));
  await screen.settle();
  screen.press(screen.getByTestId('board-selection-more'));
  await screen.settle();
  press(screen, 'Make a task');
  await screen.settle();
  assert.match(screen.getByTestId('said').props.text ?? screen.getByTestId('said').text, /near/);
});

test('a row of the app stands beside one of the board with the same name, and is there under More on a phone', async () => {
  const screen = await renderPage(
    pageOf(`elementMenu={() => [{ id: 'fit', label: 'Fit the team', onClick: () => said.set('fitted') }]}`, ''),
    { env: { ...wide, sizeClass: 'compact', pointer: 'coarse', viewport: { width: 390, height: 700 } } },
  );
  layBoard(screen, 'board', 390, 700);
  await screen.settle();
  screen.press(screen.getByTestId('board-tool-more'));
  await screen.settle();
  assert.ok(screen.getByTestId('board-menu-fit'));
  press(screen, 'Fit the team');
  await screen.settle();
  assert.match(screen.getByTestId('said').props.text ?? screen.getByTestId('said').text, /fitted/);
});

test('a page that supplies its own export hides Copy as SVG for a selection', async () => {
  for (const shown of [true, false]) {
    const screen = await renderPage(pageOf(shown ? '' : 'hasExport={false}', ''), { env: wide });
    layBoard(screen, 'board', at.width, at.height);
    tap(screen, middleOf(screen, 'near'));
    await screen.settle();
    screen.press(screen.getByTestId('board-selection-more'));
    await screen.settle();
    assert.equal(screen.queryAll(node => node.testId === 'board-selection-copySvg').length, Number(shown));
  }
});

test('the page says at first whether the grid shows, whether a picture can be taken out, and whether Undo is there without the tools', async () => {
  const source = await seeded();
  const screen = await open(source, wide, {}, 'hasToolbar={false} hasExport={false} defaultGrid');
  assert.ok(screen.getByTestId('board-undo'));
  screen.fire(surface(screen).parent, 'onContextMenu', JSON.stringify({ pageX: 500, pageY: 600, pointer: 'mouse' }));
  await screen.settle();
  assert.equal(screen.getByTestId('board-menu-grid').props.ariaChecked, 1);
  assert.equal(screen.queryAll(({ testId }) => /board-menu-(savePicture|copyPicture)/.test(testId ?? '')).length, 0);
  source.close();
});

for (const pointer of ['fine', 'coarse']) test(`with a ${pointer} pointer a step of a pan, a drag, the pen or the laser runs little of the editor, and no more of it on a large drawing`, async () => {
  const runs = [];
  for (const count of [4, 400]) {
    const cols = Math.ceil(Math.sqrt(count));
    const elements = Array.from({ length: count }, (_, i) => shape(`s${i}`, 'rectangle', (i % cols) * 260, Math.floor(i / cols) * 180, 160, 90));
    const source = await seeded({ load: async () => ({ text: fileOf(elements), version: '1' }) });
    const screen = await open(source, { ...wide, pointer });
    screen.command('Mod+0');
    await screen.settle();
    const send = (phase, x, y, more = {}) => screen.pointer(surface(screen), { phase, x, y, pointerType: 'mouse', ...at, ...more });
    const after = step => { step(); step(); return screen.lastRender().components; };
    const pan = () => screen.wheel(surface(screen), { x: 400, y: 300, ...at, deltaX: 3, deltaY: 2 });
    const panned = after(pan);
    const listed = new Set(screen.queryAll(({ testId }) => testId?.startsWith('board-s')).map(({ testId }) => testId));
    const [x, y] = elements.filter(({ id }) => listed.has(`board-${id}`)).map(({ id }) => middleOf(screen, id)).find(([left, top]) => left > 150 && left < 850 && top > 150 && top < 500);
    tap(screen, [x, y]);
    await screen.settle();
    const selectedPan = after(pan);
    send('down', x, y);
    let way = 0;
    const dragged = after(() => send('move', x + (way += 9), y));
    send('up', x + way, y, { taps: 0 });
    await screen.settle();
    screen.press(screen.getByTestId('board-tool-pen'));
    send('down', 300, 300);
    const drawn = after(() => send('move', 300 + (way += 9), 300));
    send('up', 300 + way, 300, { taps: 0 });
    // For fingers the laser is behind More, and a pan there leaves the rows of both menus alone.
    if (pointer === 'coarse') {
      runs.push([panned, selectedPan, dragged, drawn]);
      continue;
    }
    screen.press(screen.getByTestId('board-tool-laser'));
    send('down', 300, 300);
    const pointed = after(() => send('move', 300 + (way += 9), 300));
    runs.push([panned, selectedPan, dragged, drawn, pointed]);
  }
  assert.deepEqual(runs[0], runs[1]);
  assert.ok(runs[1].every(count => count <= 9), String(runs[1]));
});

test('a drawing of thousands opens, and moving all of it is one change', async () => {
  const elements = Array.from({ length: 1_500 }, (_, i) => shape(`s${i}`, 'rectangle', (i % 40) * 260, Math.floor(i / 40) * 180, 160, 90));
  const source = await seeded({ load: async () => ({ text: fileOf(elements), version: '1' }) });
  const screen = await open(source, wide);
  assert.ok(surface(screen));
  const { revision } = source.getState();
  keysOf(screen).selectAll();
  await screen.settle();
  assert.equal(source.getState().selectedIds.length > 0, true);
  const [x, y] = middleOf(screen, 's0');
  const send = (phase, dx, dy) => screen.pointer(surface(screen), { phase, x: x + dx, y: y + dy, pointerType: 'mouse', ...at, ...(phase === 'up' ? { taps: 0 } : {}) });
  /** Where each layer of tiles stands. */
  const sheets = () => screen.queryAll(({ props }) => Array.isArray(props?.transform?.translate) && props.width === 0).map(({ props, children }) => [...props.transform.translate, children.flatMap(({ children }) => children).filter(({ tag }) => tag === 'canvas').length]);
  send('down', 0, 0);
  send('move', 40, 20);
  const before = sheets();
  send('move', 80, 40);
  const [dx, dy] = [40, 20];
  assert.deepEqual(sheets(), before.map(([left, top, count]) => (count ? [left + dx, top + dy, count] : [left, top, count])), 'the same tiles go along');
  assert.ok(before.some(([, , count]) => count > 0));
  send('up', 80, 40);
  await screen.settle();
  assert.ok(middleOf(screen, 's0')[0] > x + 60 && source.getState().revision === revision, 'it shows before all of it is on its way');
  screen.advance(1);
  await screen.settle();
  const moved = source.getState();
  assert.equal(moved.revision, revision + 1);
  assert.ok(moved.drawing.elements.every(({ x }, i) => x > elements[i].x));
});

test('a held arrow key the board cannot follow goes on in larger steps, before whatever is done next', async () => {
  const source = await seeded();
  const screen = await open(source, wide);
  tap(screen, middleOf(screen, 'login'));
  await screen.settle();
  const yOf = (id = 'login') => source.getState().drawing.elements.find(element => element.id === id).y;
  const heard = screen.now - 60_000;
  const hold = (...times) => {
    for (const time of times) {
      screen.rerender({ now: heard + time });
      screen.key(screen.getByTestId('board-keys'), 'ArrowDown');
    }
  };
  const undo = async () => {
    screen.press(screen.getByTestId('board-undo'));
    await screen.settle();
  };
  const { revision } = source.getState();
  hold(0, 30, 60, 90, 120, 150, 180, 210);
  screen.advance(1);
  await screen.settle();
  assert.equal(yOf(), 8);
  assert.equal(source.getState().revision - revision, 1);
  await undo();
  assert.equal(yOf(), 0);

  hold(5_000, 6_000, 6_030, 6_060);
  screen.advance(1);
  await screen.settle();
  assert.equal(yOf(), 4);
  await undo();
  assert.equal(yOf(), 1, 'a pause makes another step to undo, and only one');

  hold(10_000, 10_030, 10_060);
  screen.press(screen.getByTestId('board-selection-duplicate'));
  await screen.settle();
  assert.equal(yOf(), 4);
  assert.equal(yOf(source.getState().selectedIds[0]), 20, 'a copy is made of where it went');
});

const twoFingers = (screen, { lasts = 120, slip = 0, first = [500, 400] } = {}) => {
  const since = 90_000 + (twoFingers.at = (twoFingers.at ?? 0) + 5_000);
  screen.pointer(surface(screen), { phase: 'down', x: first[0], y: first[1], pointerType: 'touch', timeStamp: since, ...at });
  screen.pointer(surface(screen), { phase: 'cancel', x: first[0], y: first[1], pointerType: 'touch', timeStamp: since + 20, ...at });
  screen.pinch(surface(screen), { phase: 'start', x: 520, y: 400, source: 'touch', timeStamp: since + 20, ...at });
  screen.pinch(surface(screen), { phase: 'move', x: 520, y: 400, panX: slip, source: 'touch', timeStamp: since + 40, ...at });
  screen.pinch(surface(screen), { phase: 'end', x: 520, y: 400, source: 'touch', timeStamp: since + lasts, ...at });
  return screen.settle();
};

test('a tap of two fingers takes back the last step, says so, and neither presses nor moves anything', async () => {
  const source = await seeded();
  const screen = await open(source, { ...wide, pointer: 'coarse' });
  const count = alive(source).length;
  screen.press(screen.getByTestId('board-tool-rectangle'));
  drag(screen, [300, 520], [400, 600], { pointerType: 'touch' });
  await screen.settle();
  assert.equal(alive(source).length, count + 1);
  const before = middleOf(screen, 'login');
  for (const no of [{ lasts: 400 }, { slip: 30 }]) await twoFingers(screen, no);
  assert.equal(alive(source).length, count + 1, 'held or moved it is something else');
  await twoFingers(screen, { slip: -30 });
  assert.deepEqual(middleOf(screen, 'login'), before);
  await twoFingers(screen, { slip: 4, first: before });
  assert.equal(alive(source).length, count);
  assert.deepEqual(middleOf(screen, 'login'), before);
  assert.ok(!picked(source).includes('login'), 'what the first finger stood on is not picked');
  assert.equal(screen.queryAll(node => node.tag === 'text' && JSON.stringify(node).includes('Redo brings it back')).length, 1);
  source.close();
});

test('of a line made point by point an undo takes the last point, and a pinch adds none', async () => {
  const source = await seeded();
  const screen = await open(source, { ...wide, pointer: 'coarse' });
  const count = alive(source).length;
  screen.press(screen.getByTestId('board-tool-line'));
  await screen.settle();
  for (const point of [[300, 560], [380, 600], [460, 560]]) {
    tap(screen, point, 1, { pointerType: 'touch' });
    await screen.settle();
  }
  await twoFingers(screen, { slip: 60, first: [600, 640] });
  screen.press(screen.getByTestId('board-undo'));
  await screen.settle();
  assert.equal(alive(source).length, count);
  screen.press(screen.getByTestId('board-tool-select'));
  await screen.settle();
  assert.equal(alive(source).at(-1).points.length, 2);
  source.close();
});

test('two fingers on the end of a line made point by point neither end it nor add to it', async () => {
  const source = await seeded();
  const screen = await open(source, { ...wide, pointer: 'coarse' });
  screen.press(screen.getByTestId('board-tool-line'));
  await screen.settle();
  for (const point of [[300, 560], [380, 600], [460, 560]]) {
    tap(screen, point, 1, { pointerType: 'touch' });
    await screen.settle();
  }
  const count = alive(source).length;
  await twoFingers(screen, { slip: 60, first: [461, 561] });
  assert.equal(alive(source).length, count, 'it is not ended');
  const [x, y] = middleOf(screen, 'login');
  tap(screen, [x + 200, y + 300], 1, { pointerType: 'touch' });
  await screen.settle();
  screen.press(screen.getByTestId('board-tool-select'));
  await screen.settle();
  assert.equal(alive(source).at(-1).points.length, 4);
  source.close();
});

test('a line a save takes in while a finger is on its end is not gone on with', async () => {
  const source = await seeded({ save: async () => ({ status: 'saved', version: '2' }) });
  const screen = await open(source, { ...wide, pointer: 'coarse' });
  screen.press(screen.getByTestId('board-tool-line'));
  await screen.settle();
  for (const point of [[300, 560], [380, 600], [460, 560]]) {
    tap(screen, point, 1, { pointerType: 'touch' });
    await screen.settle();
  }
  send(screen, 'down', [461, 561], { pointerType: 'touch' });
  const saving = source.save();
  for (let i = 0; i < 5; i++) await screen.settle();
  assert.equal((await saving).status, 'saved');
  send(screen, 'cancel', [461, 561], { pointerType: 'touch' });
  await screen.settle();
  tap(screen, middleOf(screen, 'login'), 1, { pointerType: 'touch' });
  await screen.settle();
  assert.deepEqual(picked(source), ['login']);
  assert.deepEqual(alive(source).filter(({ type }) => type === 'line').map(({ points }) => points.length), [3]);
  source.close();
});

test('a shape a finger has drawn stays when a call comes, and the first finger of a pinch leaves none', async () => {
  for (const [far, isKept] of [[120, true], [12, false]]) {
    const source = await seeded();
    const screen = await open(source, { ...wide, pointer: 'coarse' });
    const count = alive(source).length;
    screen.press(screen.getByTestId('board-tool-rectangle'));
    send(screen, 'down', [200, 500], { pointerType: 'touch' });
    for (const step of [0.5, 1]) send(screen, 'move', [200 + far * step, 500 + far * step], { pointerType: 'touch' });
    // The runtime takes a finger away where it went down.
    send(screen, 'cancel', [200, 500], { pointerType: 'touch' });
    await screen.settle();
    assert.equal(alive(source).length, count + (isKept ? 1 : 0), `${far} px`);
    source.close();
  }
});

test('a stroke whose end is held becomes the shape it was meant to be; one undo gives back the stroke, going on keeps it', async () => {
  const source = await seeded({ load: async () => ({ text: fileOf([shape('from', 'rectangle', 0, 0, 100, 60), shape('to', 'rectangle', 500, 0, 100, 60)]), version: '1' }) });
  const screen = await open(source, { ...wide, pointer: 'coarse' });
  screen.press(screen.getByTestId('board-tool-pen'));
  await screen.settle();
  const draw = async (points, { ms = 700, then = [] } = {}) => {
    const [first, ...rest] = points;
    send(screen, 'down', first, { pointerType: 'touch' });
    for (const point of rest) send(screen, 'move', point, { pointerType: 'touch' });
    screen.advance(ms);
    for (const point of then) send(screen, 'move', point, { pointerType: 'touch' });
    send(screen, 'up', (then.length ? then : rest).at(-1), { pointerType: 'touch', taps: 0 });
    await screen.settle();
  };
  const ring = Array.from({ length: 49 }, (_, i) => [600 + 90 * Math.cos((i / 48) * 2 * Math.PI), 480 + 60 * Math.sin((i / 48) * 2 * Math.PI)]);
  const count = alive(source).length;
  const made = () => alive(source).slice(count).map(({ type }) => type);
  await draw(ring, { ms: 200 });
  assert.deepEqual(made(), ['freedraw'], 'not held long enough');
  await draw(ring, { then: [[720, 500], [740, 520]] });
  assert.deepEqual(made(), ['freedraw', 'freedraw'], 'gone on with');
  await draw(ring);
  assert.deepEqual(made(), ['freedraw', 'freedraw', 'ellipse']);
  const { width, height } = alive(source).at(-1);
  assert.ok(Math.abs(width / height - 1.5) < 0.1);
  screen.press(screen.getByTestId('board-undo'));
  await screen.settle();
  assert.deepEqual(made(), ['freedraw', 'freedraw', 'freedraw']);
  source.close();
});

test('a press right behind a drawn shape is one of the hand, though nothing was painted between them', async () => {
  const source = await seeded();
  const screen = await open(source);
  const count = alive(source).length;
  screen.press(screen.getByTestId('board-tool-rectangle'));
  await screen.settle();
  const on = middleOf(screen, 'login');
  drag(screen, [200, 500], [320, 580]);
  tap(screen, on);
  await screen.settle();
  assert.deepEqual([alive(source).length, picked(source)], [count + 1, ['login']]);
  source.close();
});
