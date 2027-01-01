import { test } from 'node:test';
import assert from 'node:assert/strict';
import { drawn, layBoard, renderExample, renderPage, zh } from '../testing/harness.mjs';
import { LIMITS } from '../source/limits.ts';
import { createHuapingSource } from '../source/source.ts';
import { textOps } from '../edit/edit.ts';
import { applyOps } from '../schema/index.ts';
import { byId, flow, reader, shape } from '../testing/make.mjs';
import { alive, at, broad, drag, fileOf, keysOf, middleOf, named, one, open, press, saved, seeded, surface, tap, texts, wide } from '../testing/board.mjs';

const isThere = (screen, testId) => screen.queryAll(node => node.testId === testId).length > 0;

test('a shape drawn with its tool reaches Logic, is selected, and can be undone', async () => {
  const source = await seeded();
  const screen = await open(source);
  screen.press(screen.getByTestId('board-tool-ellipse'));
  drag(screen, [300, 450], [420, 540]);
  assert.ok(screen.getByText('1 selected'), 'shown before Logic answers');
  await screen.settle();
  const made = alive(source).at(-1);
  assert.equal(made.type, 'ellipse');
  assert.deepEqual(source.getState().selectedIds, [made.id]);
  screen.press(screen.getByTestId('board-undo'));
  await screen.settle();
  assert.equal(alive(source).length, 5);
  assert.equal(screen.queryAll(node => node.testId === `board-${made.id}`).length, 0);
  screen.press(screen.getByTestId('board-redo'));
  await screen.settle();
  assert.equal(alive(source).length, 6);
  source.close();
});

test('while a shape is dragged only the layers above are drawn; its tiles follow when it is let go', async () => {
  const source = await seeded();
  const screen = await open(source);
  const [x, y] = middleOf(screen, 'login');
  const send = (phase, px, py) => screen.pointer(surface(screen), { phase, x: px, y: py, pointerType: 'mouse', ...at });
  send('down', x - 70, y);
  send('move', x - 60, y + 40);
  drawn(screen);
  send('move', x - 55, y + 60);
  assert.equal(drawn(screen).filter(({ ops }) => ops.length).length, 2, 'what moves, and the marks around it');
  send('up', x - 55, y + 60);
  assert.ok(texts(drawn(screen)).includes('Login'), 'its tile is drawn again');
  await screen.settle();
  assert.ok(byId(source.getState().drawing, 'login').y > 40);
  assert.equal(byId(source.getState().drawing, 'arrow').startBinding.elementId, 'login');
  source.close();
});

test('two fingers move the paper and drop the mark the first one began', async () => {
  const source = await seeded();
  const screen = await open(source, { ...wide, pointer: 'coarse' });
  screen.press(screen.getByTestId('board-tool-pen'));
  screen.pointer(surface(screen), { phase: 'down', x: 200, y: 200, ...at });
  screen.pointer(surface(screen), { phase: 'move', x: 230, y: 220, ...at });
  screen.pinch(surface(screen), { phase: 'start', x: 300, y: 300, ...at });
  screen.pinch(surface(screen), { phase: 'move', x: 300, y: 300, scale: 1.2, panX: 10, panY: 5, ...at });
  screen.pinch(surface(screen), { phase: 'end', x: 300, y: 300, ...at });
  await screen.settle();
  assert.equal(alive(source).length, 5);
  source.close();
});

test('once a pen has drawn, a finger moves the paper instead', async () => {
  const source = await seeded();
  const screen = await open(source, { ...wide, pointer: 'coarse' });
  screen.press(screen.getByTestId('board-tool-pen'));
  drag(screen, [200, 500], [300, 560], { pointerType: 'pen', pressure: 0.6 });
  await screen.settle();
  const stroke = alive(source).at(-1);
  assert.equal(stroke.type, 'freedraw');
  assert.equal(stroke.pressures.length, stroke.points.length);
  drag(screen, [200, 500], [300, 560], { pointerType: 'touch' });
  await screen.settle();
  assert.equal(alive(source).length, 6);
  source.close();
});

test('a double press opens the words of a shape; leaving the field writes them', async () => {
  const source = await seeded();
  const screen = await open(source);
  tap(screen, middleOf(screen, 'login'), 2);
  const field = screen.getByTestId('board-text');
  assert.equal(field.props.inputValue, 'Login');
  assert.ok(!texts(drawn(screen)).includes('Login'), 'the words are not drawn twice');
  screen.type(field, 'Sign in');
  screen.key(screen.getByTestId('board-text'), 'Escape');
  await screen.settle();
  assert.equal(byId(source.getState().drawing, 'login-text').originalText, 'Sign in');
  assert.equal(screen.queryAll(node => node.tag === 'textarea').length, 0);
  source.close();
});

test('the text tool types anywhere, and an empty text leaves nothing behind', async () => {
  const source = await seeded();
  const screen = await open(source);
  for (const [value, count] of [['', 5], ['Later', 6]]) {
    screen.press(screen.getByTestId('board-tool-text'));
    tap(screen, [200, 560]);
    if (value) screen.type(screen.getByTestId('board-text'), value);
    screen.blur(screen.getByTestId('board-text'));
    await screen.settle();
    assert.equal(alive(source).length, count);
  }
  assert.equal(alive(source).at(-1).originalText, 'Later');
  source.close();
});

test('the selection bar deletes, duplicates, locks and unlocks', async () => {
  const source = await seeded();
  const screen = await open(source);
  tap(screen, middleOf(screen, 'session'));
  screen.press(screen.getByTestId('board-selection-duplicate'));
  await screen.settle();
  assert.equal(alive(source).filter(({ type }) => type === 'rectangle').length, 3);
  screen.press(screen.getByTestId('board-selection-delete'));
  await screen.settle();
  assert.equal(alive(source).length, 5);
  screen.press(screen.getByTestId('board-login'));
  screen.press(screen.getByTestId('board-selection-more'));
  let lock = screen.getByText('Lock');
  while (lock.tag !== 'button') lock = lock.parent;
  screen.press(lock);
  await screen.settle();
  assert.equal(byId(source.getState().drawing, 'login').locked, true);
  tap(screen, middleOf(screen, 'session'));
  await screen.settle();
  tap(screen, middleOf(screen, 'login'));
  await screen.settle();
  screen.press(screen.getByTestId('board-selection-unlock'));
  await screen.settle();
  assert.equal(byId(source.getState().drawing, 'login').locked, false);
  source.close();
});

test('style changes what is selected and what is drawn next', async () => {
  const source = await seeded();
  const screen = await open(source, broad);
  tap(screen, middleOf(screen, 'login'));
  screen.press(one(screen, 'Sky'));
  screen.press(screen.getByTestId('board-style-panel-more'));
  await screen.settle();
  screen.press(one(screen, 'Hatched'));
  screen.press(one(screen, 'Sharp'));
  await screen.settle();
  const places = () => screen.queryAll(({ props }) => props.ariaLabel === 'Text alignment').length > 0;
  assert.ok(places(), 'the shape holds words');
  const login = byId(source.getState().drawing, 'login');
  assert.deepEqual([login.backgroundColor, login.fillStyle, login.roundness], ['#a5d8ff', 'hachure', null]);
  screen.press(screen.getByTestId('board-tool-diamond'));
  drag(screen, [300, 450], [420, 540]);
  await screen.settle();
  assert.equal(alive(source).at(-1).backgroundColor, '#a5d8ff');
  assert.ok(!places(), 'the new one holds none');
  source.close();
});

test('an agent suggestion is drawn over the drawing until it is accepted', async () => {
  const source = await seeded();
  const screen = await open(source);
  const agent = reader(source, { id: 'a1', label: 'Lingxi' });
  const { drawing } = source.getState();
  agent.apply(textOps(drawing, 'login', 'Welcome'));
  await screen.settle();
  assert.ok(screen.getByText('Lingxi suggests a change'));
  assert.ok(texts(drawn(screen)).includes('Welcome'), 'the suggestion shows');
  assert.equal(byId(source.getState().drawing, 'login-text').originalText, 'Login');
  screen.press(screen.getByTestId('board-suggestion-accept'));
  await screen.settle();
  assert.equal(byId(source.getState().drawing, 'login-text').originalText, 'Welcome');
  assert.equal(screen.queryAll(node => /Lingxi/.test(node.text ?? '')).length, 0, 'nothing left to answer');
  source.close();
});

test('an agent that draws at once is named, and one press takes it back', async () => {
  const source = await seeded();
  const screen = await open(source);
  reader(source, { id: 'a1', label: 'Lingxi' }).apply([{ op: 'add', elements: [shape('new', 'diamond', 100, 200, 90, 60)] }], { mode: 'direct' });
  await screen.settle();
  assert.ok(screen.getByText('Lingxi changed the drawing'));
  screen.press(screen.getByTestId('board-agent-undo'));
  await screen.settle();
  assert.equal(alive(source).length, 5);
  assert.equal(screen.queryAll(node => node.text === 'Lingxi changed the drawing').length, 0);
  source.close();
});

test('dismissing a direct edit leaves the change on the drawing', async () => {
  const source = await seeded();
  const screen = await open(source);
  reader(source, AGENT).edit(plan => plan.move('login', 40, 0), { mode: 'direct' });
  await screen.settle();
  screen.press(screen.getByTestId('board-agent-dismiss'));
  await screen.settle();
  assert.equal(screen.queryAll(node => node.testId === 'board-agent').length, 0);
  assert.equal(byId(source.getState().drawing, 'login').x, 40);
  source.close();
});

test('a conflict asks which drawing to keep', async () => {
  const other = JSON.stringify({ type: 'excalidraw', version: 2, elements: [shape('theirs', 'ellipse', 0, 0, 50, 50)] });
  const source = createHuapingSource({ key: 'flow', load: async () => ({ text: JSON.stringify({ type: 'excalidraw', version: 2, elements: flow().elements }), version: '1' }), save: async () => ({ status: 'conflict', remoteVersion: '2', remoteText: other }) });
  await source.open();
  const screen = await open(source);
  source.apply([{ op: 'delete', ids: ['arrow'] }]);
  await saved(screen, source);
  screen.press(one(screen, 'Take the other one'));
  assert.ok(byId(source.getState().drawing, 'login'), 'asked first');
  screen.press(named(screen, 'Take the other one').at(-1));
  await screen.settle();
  assert.deepEqual(alive(source).map(({ id }) => id), ['theirs']);
  assert.ok(screen.getByTestId('board-theirs'));
  screen.press(screen.getByTestId('board-undo'));
  await screen.settle();
  assert.ok(screen.getByTestId('board-login') && !isThere(screen, 'board-theirs'), 'one undo, and the own drawing is back');
  screen.press(screen.getByTestId('board-redo'));
  await screen.settle();
  assert.ok(screen.getByTestId('board-theirs') && !isThere(screen, 'board-login'));
  source.close();
});

test('a drawing that may only be read shows no tools and cannot be changed', async () => {
  const source = createHuapingSource({ key: 'flow', load: async () => ({ text: JSON.stringify({ type: 'excalidraw', version: 2, elements: flow().elements }), version: '1', readOnly: true }) });
  await source.open();
  const screen = await open(source);
  assert.equal(screen.queryAll(node => String(node.testId).startsWith('board-tool')).length, 0);
  drag(screen, middleOf(screen, 'login'), [600, 600]);
  await screen.settle();
  assert.equal(byId(source.getState().drawing, 'login').x, 0);
  source.close();
});

test('a drawing the page holds is edited, undone and handed back', async () => {
  const screen = await renderExample('HuapingEditor/HuapingEditor', 'Whiteboard', { env: wide });
  layBoard(screen, 'board', at.width, at.height);
  const before = Number(screen.queryAll(node => /^\d+ elements$/.test(node.text ?? ''))[0].text.split(' ')[0]);
  screen.command('2');
  drag(screen, [40, 620], [120, 680]);
  assert.ok(screen.getByText(`${before + 1} elements`));
  screen.press(screen.getByTestId('board-undo'));
  assert.ok(screen.getByText(`${before} elements`));
  screen.press(screen.getByTestId('board-redo'));
  assert.ok(screen.getByText(`${before + 1} elements`));
});

test('on a phone the style is behind a button; the words follow the page language', async () => {
  const phone = { sizeClass: 'compact', pointer: 'coarse', ...zh.env };
  const screen = await renderExample('HuapingEditor/HuapingEditor', 'Whiteboard', { env: phone });
  layBoard(screen, 'board', 390, 700);
  assert.equal(named(screen, '描边').length, 0);
  screen.press(screen.getByTestId('board-try'));
  screen.press(screen.getByTestId('board-style'));
  assert.ok(named(screen, '描边').length > 0);
  assert.ok(screen.getByText('已选 1 项'));
});

/** A page whose connection to Logic can be cut. */
async function openCuttable(source) {
  const channels = [];
  const screen = await renderPage(
    linked => `import { useView } from '@lingxia/view';
import { HuapingEditor } from ${JSON.stringify(`${linked}/src/HuapingEditor/HuapingEditor`)};
export function render() {
  const { actions } = useView();
  return <page><HuapingEditor channel={actions.syncDrawing} drawingKey="flow" data-testid="board" className="grow" /></page>;
}
`,
    { env: wide, channels: { syncDrawing: (params, channel) => { channels.push(channel); source.serve(params, channel); } } },
  );
  await screen.settle();
  layBoard(screen, 'board', at.width, at.height);
  return { screen, cut: async () => { channels.at(-1).close({ code: 'E_NETWORK', message: 'gone' }); await screen.settle(); } };
}

test('what is drawn while the connection is gone stays, and is sent once it is back', async () => {
  const source = await seeded();
  const { screen, cut } = await openCuttable(source);
  await cut();
  assert.ok(screen.getByTestId('board-lost'));
  screen.press(screen.getByTestId('board-tool-ellipse'));
  drag(screen, [300, 450], [420, 540]);
  screen.press(screen.getByTestId('board-tool-diamond'));
  drag(screen, [500, 450], [620, 540]);
  await screen.settle();
  assert.equal(alive(source).length, 5);
  press(screen, 'Connect again');
  await screen.settle();
  assert.deepEqual(alive(source).slice(5).map(({ type }) => type), ['ellipse', 'diamond']);
  assert.equal(screen.queryAll(node => node.testId === 'board-lost').length, 0);
  source.close();
});

test('a press beside the words being typed ends them and does nothing else', async () => {
  const source = await seeded();
  const screen = await open(source);
  screen.press(screen.getByTestId('board-tool-text'));
  tap(screen, [200, 560]);
  screen.type(screen.getByTestId('board-text'), 'Later');
  tap(screen, [500, 600]);
  await screen.settle();
  assert.equal(alive(source).at(-1).originalText, 'Later');
  assert.equal(screen.queryAll(node => node.tag === 'textarea').length, 0);
  tap(screen, middleOf(screen, 'login'), 2);
  screen.type(screen.getByTestId('board-text'), 'Sign in');
  screen.press(screen.getByTestId('board-tool-pen'));
  await screen.settle();
  assert.equal(byId(source.getState().drawing, 'login-text').originalText, 'Sign in');
  source.close();
});

test('on a touch screen typing ends with Done', async () => {
  const source = await seeded();
  const screen = await open(source, { ...wide, pointer: 'coarse' });
  tap(screen, middleOf(screen, 'login'), 2);
  screen.type(screen.getByTestId('board-text'), 'Sign in');
  screen.press(screen.getByTestId('board-done'));
  await screen.settle();
  assert.equal(byId(source.getState().drawing, 'login-text').originalText, 'Sign in');
  source.close();
});

test('words typed on a shape someone takes away stay as a text', async () => {
  const source = await seeded();
  const screen = await open(source);
  tap(screen, middleOf(screen, 'login'), 2);
  screen.type(screen.getByTestId('board-text'), 'Sign in');
  source.apply([{ op: 'delete', ids: ['login', 'login-text'] }]);
  await screen.settle();
  screen.key(screen.getByTestId('board-text'), 'Escape');
  await screen.settle();
  const text = alive(source).at(-1);
  assert.deepEqual([text.type, text.originalText, text.containerId], ['text', 'Sign in', null]);
  source.close();
});

test('a frame is renamed by a double press on its edge', async () => {
  const source = await seeded({ load: async () => ({ text: fileOf([{ ...shape('f', 'frame', 0, 0, 400, 300), name: 'Plan' }]), version: '1' }) });
  const screen = await open(source);
  const { props, parent } = screen.getByTestId('board-f');
  tap(screen, [props.insetLeft + parent.props.transform.translate[0], props.insetTop + 60 + parent.props.transform.translate[1]], 2);
  const field = screen.getByTestId('board-text');
  assert.equal(field.props.inputValue, 'Plan');
  assert.ok(!texts(drawn(screen)).includes('Plan'), 'the name is not drawn under the field');
  screen.type(field, 'Launch');
  screen.key(screen.getByTestId('board-text'), 'Escape');
  await screen.settle();
  assert.deepEqual(alive(source).map(({ type, name }) => [type, name]), [['frame', 'Launch']]);
  source.close();
});

test('a failed save says so and can be tried again', async () => {
  let fails = true;
  const source = await seeded({ saveMode: 'auto', save: async () => (fails ? { status: 'failed', error: 'offline' } : { status: 'saved', version: '2' }) });
  const screen = await open(source);
  source.apply([{ op: 'delete', ids: ['arrow'] }]);
  await saved(screen, source);
  assert.ok(screen.getByTestId('board-save-failed'));
  fails = false;
  press(screen, 'Try again');
  await screen.settle();
  assert.equal(source.getState().saveStatus, 'saved');
  assert.equal(screen.queryAll(node => node.testId === 'board-save-failed').length, 0);
  source.close();
});

test('leaving with unsaved changes offers to save them first', async () => {
  const saves = [];
  const source = await seeded({ save: async ({ text }) => { saves.push(text); return { status: 'saved', version: '2' }; } });
  const screen = await open(source);
  source.apply([{ op: 'delete', ids: ['arrow'] }]);
  await screen.settle();
  screen.requestLeave('back');
  press(screen, 'Save and leave');
  await screen.settle();
  assert.equal(saves.length, 1);
  assert.equal(source.getState().saveStatus, 'saved');
  assert.equal(screen.takeRequests().filter(({ method }) => method === 'host.navigation.leave').length, 1);
  source.close();
});

test('a suggestion out of sight is brought into it, and counted as a person would', async () => {
  const source = await seeded();
  const screen = await open(source);
  screen.press(screen.getByTestId('board-tool-ellipse'));
  drag(screen, [300, 450], [420, 540]);
  await screen.settle();
  let { drawing } = source.getState();
  const ops = [{ op: 'add', elements: [shape('far', 'rectangle', 9000, 9000, 180, 80)] }];
  drawing = applyOps(drawing, ops).drawing;
  ops.push(...textOps(drawing, 'far', 'Far away'));
  reader(source, { id: 'a1', label: 'Lingxi' }).apply(ops);
  await screen.settle();
  assert.ok(screen.getByText('Lingxi suggests a change'), 'a shape with its words is one change');
  assert.ok(!texts(drawn(screen)).includes('Far away'));
  screen.press(screen.getByTestId('board-show'));
  assert.ok(texts(drawn(screen)).includes('Far away'));
  assert.equal(screen.queryAll(node => node.text === 'Show').length, 0);
  source.close();
});

test('an empty drawing shows a waiting suggestion in place of its hint', async () => {
  const source = await seeded({ load: async () => ({ text: '', version: '1' }) });
  reader(source, { id: 'a1', label: 'Lingxi' }).apply([{ op: 'add', elements: [shape('far', 'rectangle', 9000, 9000, 180, 80)] }]);
  const screen = await open(source);
  assert.equal(screen.queryAll(node => node.text === 'Pick a tool and start drawing').length, 0);
  assert.equal(screen.queryAll(node => node.text === 'Show').length, 0, 'the fit takes it in');
  source.close();
});

test('a pen starts thin, and its width is its own', async () => {
  const source = await seeded();
  const screen = await open(source, broad);
  screen.press(screen.getByTestId('board-tool-pen'));
  screen.press(one(screen, 'Extra bold'));
  drag(screen, [200, 500], [300, 560]);
  screen.press(screen.getByTestId('board-tool-rectangle'));
  drag(screen, [400, 500], [500, 560]);
  await screen.settle();
  assert.deepEqual(alive(source).slice(5).map(({ strokeWidth }) => strokeWidth), [2, 2]);
  screen.press(screen.getByTestId('board-tool-rectangle'));
  screen.press(one(screen, 'Extra bold'));
  screen.press(screen.getByTestId('board-tool-pen'));
  screen.press(one(screen, 'Thin'));
  drag(screen, [200, 600], [300, 660]);
  screen.press(screen.getByTestId('board-tool-rectangle'));
  drag(screen, [400, 600], [500, 660]);
  await screen.settle();
  assert.deepEqual(alive(source).slice(7).map(({ strokeWidth }) => strokeWidth), [0.5, 4]);
  source.close();
});

test('a file with very long words, far from the middle, opens and is dragged as any other', async () => {
  const far = 400_000;
  const long = '画'.repeat(5000);
  const elements = [
    { ...shape('a', 'rectangle', far, far, 180, 80), backgroundColor: '#ffc9c9', link: `https://example.com/${'x'.repeat(3000)}` },
    { id: 'words', type: 'text', x: far, y: far + 200, width: 100, height: 25, text: `${long}\u0000\ud800`, fontSize: 20 },
    { ...shape('f', 'frame', far - 200, far - 200, 800, 800), name: long },
  ];
  const source = await seeded({ load: async () => ({ text: fileOf(elements), version: '1' }) });
  const screen = await open(source);
  tap(screen, middleOf(screen, 'a'));
  await screen.settle();
  drag(screen, middleOf(screen, 'a'), [middleOf(screen, 'a')[0] + 50, middleOf(screen, 'a')[1]], { ctrlKey: true });
  await screen.settle();
  assert.ok(byId(source.getState().drawing, 'a').x > far);
  for (const { props } of screen.queryAll(node => node.props.transform?.translate)) for (const by of props.transform.translate) if (typeof by === 'number') assert.ok(Math.abs(by) < 16_384, `${by}`);
  for (const { props } of screen.queryAll(node => node.props.ariaLabel)) assert.ok(Buffer.byteLength(props.ariaLabel) <= 1024);
  source.close();
});

const AGENT = { kind: 'agent', id: 'a1', label: 'Lingxi' };

test('a copy that the person called off is not said to be saved', async () => {
  let remote = { text: fileOf(flow().elements), version: '1' };
  let status = 'canceled';
  const source = await seeded({ load: async () => remote, save: async ({ baseVersion }) => ({ status: baseVersion === remote.version ? 'saved' : 'conflict', version: '3' }), saveAs: async () => ({ status }) });
  const screen = await open(source, wide);
  remote = { text: fileOf([shape('theirs', 'ellipse', 0, 0, 90, 90)]), version: '2' };
  source.edit(plan => plan.move('login', 30, 0), { by: 'person' });
  await saved(screen, source);
  const isSaid = () => screen.queryAll(node => node.testId === 'board-copied').length > 0;
  screen.press(screen.getByTestId('board-conflict-copy'));
  await screen.settle();
  assert.deepEqual([isSaid(), source.getState().saveStatus], [false, 'conflict']);
  status = 'saved';
  screen.press(screen.getByTestId('board-conflict-copy'));
  await screen.settle();
  assert.equal(isSaid(), true);
  await source.close({ force: true });
});

test('what is moved offline lands on a shape someone else has moved meanwhile, and the rest with it', async () => {
  const source = await seeded();
  const { screen, cut } = await openCuttable(source);
  await cut();
  drag(screen, middleOf(screen, 'login'), [middleOf(screen, 'login')[0] + 40, middleOf(screen, 'login')[1] + 40]);
  for (let i = 0; i < 3; i++) {
    screen.press(screen.getByTestId('board-tool-ellipse'));
    drag(screen, [100 + i * 150, 500], [180 + i * 150, 560]);
  }
  source.apply([{ op: 'update', id: 'login', set: { x: -50, backgroundColor: '#ffc9c9' } }]);
  press(screen, 'Connect again');
  await screen.settle();
  const login = byId(source.getState().drawing, 'login');
  assert.deepEqual([Math.round(login.x), login.backgroundColor], [40, '#ffc9c9']);
  assert.equal(alive(source).filter(({ type }) => type === 'ellipse').length, 3 + flow().elements.filter(({ type }) => type === 'ellipse').length);
  source.close();
});

test('hundreds of strokes drawn offline all arrive', async () => {
  const source = await seeded();
  const { screen, cut } = await openCuttable(source);
  await cut();
  screen.press(screen.getByTestId('board-tool-pen'));
  for (let i = 0; i < 300; i++) drag(screen, [100 + (i % 20) * 30, 400 + Math.floor(i / 20) * 10], [110 + (i % 20) * 30, 405 + Math.floor(i / 20) * 10]);
  press(screen, 'Connect again');
  await screen.settle();
  assert.equal(alive(source).filter(({ type }) => type === 'freedraw').length, 300);
  source.close();
});

test('while Logic is still loading after a reconnect, the page is not yet connected', async () => {
  const source = await seeded({ save: async () => ({ status: 'saved', version: '2' }) });
  const channels = [];
  let isSlow = false;
  const waiting = [];
  const screen = await renderPage(
    linked => `import { useView } from '@lingxia/view';
import { HuapingEditor } from ${JSON.stringify(`${linked}/src/HuapingEditor/HuapingEditor`)};
export function render() {
  const { actions } = useView();
  return <page><HuapingEditor channel={actions.syncDrawing} drawingKey="flow" data-testid="board" className="grow" /></page>;
}
`,
    { env: wide, channels: { syncDrawing: (params, channel) => { channels.push(channel); if (isSlow) waiting.push(() => source.serve(params, channel)); else source.serve(params, channel); } } },
  );
  await screen.settle();
  layBoard(screen, 'board', at.width, at.height);
  tap(screen, middleOf(screen, 'login'));
  await screen.settle();
  isSlow = true;
  channels.at(-1).close({ code: 'E_NETWORK', message: 'gone' });
  await screen.settle();
  screen.press(screen.getByTestId('board-tool-ellipse'));
  drag(screen, [300, 450], [420, 540]);
  press(screen, 'Connect again');
  await screen.settle();
  assert.ok(screen.getByTestId('board-lost'));
  screen.requestLeave('back');
  assert.ok(screen.getByText('Keep drawing'), 'what was drawn is not in Logic yet');
  press(screen, 'Keep drawing');
  waiting[0]();
  await screen.settle();
  assert.equal(screen.queryAll(node => node.testId === 'board-lost').length, 0);
  assert.equal(alive(source).length, 6);
  source.close();
});

test('Logic hears again what is selected after a reconnect', async () => {
  const source = await seeded();
  const { screen, cut } = await openCuttable(source);
  tap(screen, middleOf(screen, 'login'));
  await screen.settle();
  assert.deepEqual(source.getState().selectedIds, ['login']);
  await cut();
  assert.deepEqual(source.getState().selectedIds, []);
  press(screen, 'Connect again');
  await screen.settle();
  assert.deepEqual(source.getState().selectedIds, ['login']);
  source.close();
});

test('a gesture stays where it is when something lands far away', async () => {
  const source = await seeded();
  const screen = await open(source);
  screen.press(screen.getByTestId('board-tool-pen'));
  const send = (phase, x, y) => screen.pointer(surface(screen), { phase, x, y, pointerType: 'mouse', ...at });
  send('down', 200, 500);
  send('move', 250, 500);
  source.apply([{ op: 'add', elements: [shape('far', 'rectangle', 9000, 9000, 100, 100)] }]);
  await screen.settle();
  send('move', 300, 500);
  send('up', 300, 500);
  await screen.settle();
  const stroke = alive(source).find(({ type }) => type === 'freedraw');
  assert.ok(stroke.height < 1, `${stroke.height}`);
  assert.ok(Math.abs(stroke.width - 100) < 30, `${stroke.width}`);
  source.close();
});

test('the finger a pinch leaves behind moves the paper', async () => {
  const source = await seeded();
  const screen = await open(source, { ...wide, pointer: 'coarse' });
  screen.press(screen.getByTestId('board-tool-pen'));
  screen.pinch(surface(screen), { phase: 'start', x: 300, y: 300, ...at });
  screen.pinch(surface(screen), { phase: 'end', x: 300, y: 300, ...at });
  drag(screen, [200, 500], [300, 560], { pointerType: 'touch' });
  await screen.settle();
  assert.equal(alive(source).length, 5);
  screen.advance(1000);
  drag(screen, [200, 500], [300, 560], { pointerType: 'touch' });
  await screen.settle();
  assert.equal(alive(source).length, 6);
  source.close();
});

test('a field closed as it was opened changes nothing', async () => {
  const source = await seeded();
  const screen = await open(source);
  tap(screen, middleOf(screen, 'login'), 2);
  source.apply(textOps(source.getState().drawing, 'login', 'Welcome'));
  await screen.settle();
  screen.key(screen.getByTestId('board-text'), 'Escape');
  await screen.settle();
  assert.equal(byId(source.getState().drawing, 'login-text').originalText, 'Welcome');
  tap(screen, middleOf(screen, 'login'), 2);
  source.apply([{ op: 'delete', ids: ['login', 'login-text'] }]);
  await screen.settle();
  screen.key(screen.getByTestId('board-text'), 'Escape');
  await screen.settle();
  assert.equal(alive(source).length, 3);
  source.close();
});

test('long words land, and those a full drawing does not take can be copied, and hold nobody in the field', async () => {
  const roomy = await seeded();
  const page = await open(roomy);
  tap(page, middleOf(page, 'login'), 2);
  const many = '画'.repeat(20_000);
  page.type(page.getByTestId('board-text'), many);
  page.key(page.getByTestId('board-text'), 'Escape');
  await page.settle();
  assert.equal(byId(roomy.getState().drawing, 'login-text').originalText, many);
  roomy.close();

  const [first, ...others] = flow().elements;
  const source = await seeded({ load: async () => ({ text: fileOf([{ ...first, customData: { note: 'x'.repeat(LIMITS.bytes - 20_000) } }, ...others]), version: '1' }) });
  const screen = await open(source);
  tap(screen, middleOf(screen, 'login'), 2);
  const words = '画'.repeat(12_000);
  screen.type(screen.getByTestId('board-text'), words);
  tap(screen, [500, 640]);
  await screen.settle();
  assert.equal(screen.getByTestId('board-text').props.inputValue, words, 'a tap beside it does not throw them away');
  assert.ok(screen.getByText('The drawing is full: delete something, or go on in a new one'));
  screen.key(screen.getByTestId('board-text'), 'Escape');
  await screen.settle();
  assert.ok(!isThere(screen, 'board-text'));
  screen.press(screen.getByTestId('board-words-left-copy'));
  assert.deepEqual(screen.clipboard.map(({ text }) => text), [words]);
  screen.requestLeave('back');
  await screen.settle();
  press(screen, 'Keep drawing');
  await screen.settle();
  screen.press(named(screen, 'Dismiss')[0]);
  await screen.settle();
  assert.ok(!isThere(screen, 'board-words-left'));
  source.close();
});

test('leaving asks about words still being typed, and saves them', async () => {
  const saves = [];
  const source = await seeded({ saveMode: 'auto', save: async ({ text }) => { saves.push(text); return { status: 'saved', version: '2' }; } });
  const screen = await open(source);
  tap(screen, middleOf(screen, 'login'), 2);
  screen.type(screen.getByTestId('board-text'), 'Sign in');
  screen.requestLeave('back');
  press(screen, 'Save and leave');
  await screen.settle();
  assert.match(saves.at(-1), /Sign in/);
  source.close();
});

test('an agent’s direct changes are taken back one after the other, and so is its own taking back', async () => {
  const source = await seeded();
  const screen = await open(source);
  const agent = reader(source, AGENT);
  for (const id of ['one', 'two', 'three']) agent.apply([{ op: 'add', elements: [shape(id, 'rectangle', 0, 300, 90, 90)] }], { mode: 'direct' });
  await screen.settle();
  agent.undo();
  await screen.settle();
  const undoInNotice = () => screen.press(screen.getByTestId('board-agent-undo'));
  undoInNotice();
  await screen.settle();
  assert.equal(alive(source).length, 8);
  undoInNotice();
  await screen.settle();
  undoInNotice();
  await screen.settle();
  assert.deepEqual(alive(source).slice(5).map(({ id }) => id), ['three']);
  assert.equal(screen.queryAll(node => node.testId === 'board-agent').length, 0);
  source.close();
});

test('a shortcut does not reach the drawing behind a question', async () => {
  const source = await seeded({ save: async () => ({ status: 'saved', version: '2' }) });
  const screen = await open(source);
  source.apply([{ op: 'delete', ids: ['arrow'] }]);
  tap(screen, middleOf(screen, 'login'));
  await screen.settle();
  screen.requestLeave('back');
  assert.ok(screen.command('Mod+D'));
  await screen.settle();
  assert.equal(alive(source).length, 4);
  source.close();
});

test('a drawing the app removed says so, and is only read', async () => {
  const source = await seeded();
  const screen = await open(source);
  source.discard();
  await screen.settle();
  assert.ok(screen.getByText('This drawing was deleted'));
  assert.equal(screen.queryAll(node => node.text === 'Connect again').length, 0);
  assert.equal(screen.queryAll(node => node.testId === 'board-tool-pen').length, 0);
});

test('an element whose id is a paragraph is on the page as any other', async () => {
  const id = 'long '.repeat(200);
  const source = await seeded({ load: async () => ({ text: fileOf([{ ...shape(id, 'rectangle', 0, 0, 180, 80), backgroundColor: '#ffc9c9' }]), version: '1' }) });
  const screen = await open(source);
  for (const node of screen.queryAll(node => node.testId)) assert.ok(node.testId.length < 256);
  tap(screen, [500, 350]);
  await screen.settle();
  assert.deepEqual(source.getState().selectedIds, [id]);
  source.close();
});

const menuAt = (screen, [x, y]) => {
  screen.pointer(surface(screen), { phase: 'hover', x, y, pointerType: 'mouse', ...at });
  screen.fire(surface(screen).parent, 'onContextMenu', JSON.stringify({ pageX: x, pageY: y, pointer: 'mouse' }));
};
const there = (screen, id) => screen.queryAll(node => node.testId === id).length > 0;

test('the menu of the board is about what is under the pointer', async () => {
  const source = await seeded();
  const screen = await open(source);
  menuAt(screen, [500, 600]);
  assert.ok(there(screen, 'board-menu-selectAll') && !there(screen, 'board-menu-remove'), 'nothing is picked there');
  screen.press(screen.getByTestId('board-menu-selectAll'));
  assert.ok(screen.getByText('3 selected'));
  screen.press(screen.getByTestId('board-login'));
  menuAt(screen, middleOf(screen, 'session'));
  screen.press(screen.getByTestId('board-menu-remove'));
  await screen.settle();
  assert.deepEqual(alive(source).map(({ id }) => id).sort(), ['arrow', 'login', 'login-text']);
  source.close();
});

test('what is copied is pasted at the pointer, and goes to the clipboard for other apps', async () => {
  const source = await seeded();
  const screen = await open(source);
  menuAt(screen, middleOf(screen, 'login'));
  screen.press(screen.getByTestId('board-menu-copy'));
  await screen.settle();
  const [{ text }] = screen.clipboard;
  assert.deepEqual(JSON.parse(text).elements.map(({ id }) => id), ['login', 'login-text']);
  menuAt(screen, [500, 600]);
  screen.press(screen.getByTestId('board-menu-paste'));
  await screen.settle();
  assert.equal(alive(source).length, 7);
  screen.press(screen.getByTestId('board-tool-text'));
  tap(screen, [200, 620]);
  screen.type(screen.getByTestId('board-text'), text);
  tap(screen, [800, 100]);
  await screen.settle();
  assert.equal(alive(source).length, 8);
  assert.ok(alive(source).some(({ type, originalText }) => type === 'text' && originalText === text), 'in a field a drawing is the letters it is');
  source.close();
});

test('a tool that is kept draws again and again', async () => {
  const source = await seeded();
  const screen = await open(source);
  screen.press(screen.getByTestId('board-tool-keep'));
  screen.press(screen.getByTestId('board-tool-ellipse'));
  drag(screen, [300, 450], [380, 500]);
  drag(screen, [450, 450], [530, 500]);
  await screen.settle();
  assert.equal(alive(source).filter(({ type }) => type === 'ellipse').length, 2);
  source.close();
});

test('once a pen has drawn, a button gives drawing back to the finger', async () => {
  const source = await seeded();
  const screen = await open(source);
  screen.press(screen.getByTestId('board-tool-pen'));
  assert.ok(!there(screen, 'board-tool-finger'));
  drag(screen, [300, 450], [380, 500], { pointerType: 'pen' });
  await screen.settle();
  screen.press(screen.getByTestId('board-tool-finger'));
  drag(screen, [300, 550], [380, 600], { pointerType: 'touch' });
  await screen.settle();
  assert.equal(alive(source).filter(({ type }) => type === 'freedraw').length, 2);
  source.close();
});

test('a suggestion takes the place of what it changes, and the original is one press away', async () => {
  const source = await seeded();
  const screen = await open(source);
  const agent = reader(source, { id: 'a1', label: 'Lingxi' });
  agent.apply(textOps(source.getState().drawing, 'login', 'Welcome'));
  agent.apply([{ op: 'delete', ids: ['arrow'] }]);
  await screen.settle();
  const words = () => texts(drawn(screen));
  const shown = words();
  assert.ok(shown.includes('Welcome') && !shown.includes('Login'), 'not both on top of each other');
  assert.ok(screen.getByText('1 of 2'));
  const before = screen.getByTestId('board-before');
  screen.press(before);
  const original = words();
  assert.ok(original.includes('Login') && !original.includes('Welcome'));
  source.close();
});

test('a link is set, opened and taken away from the menu', async () => {
  const source = await seeded();
  const screen = await renderPage(
    linked => `import { useLocal, useView } from '@lingxia/view';
import { HuapingEditor } from ${JSON.stringify(`${linked}/src/HuapingEditor/HuapingEditor`)};
export function render() {
  const { actions } = useView();
  const opened = useLocal('');
  const picked = useLocal('');
  return <page><text data-testid="opened">{opened.value}</text><text data-testid="picked">{picked.value}</text><HuapingEditor channel={actions.syncDrawing} drawingKey="flow" onLinkClick={(href, { elementId }) => opened.set(elementId + ' ' + href)} onSelectedIdsChange={ids => picked.set(ids.join())} data-testid="board" className="grow" /></page>;
}
`,
    { env: wide, channels: { syncDrawing: (params, channel) => source.serve(params, channel) } },
  );
  await screen.settle();
  layBoard(screen, 'board', at.width, at.height);
  menuAt(screen, middleOf(screen, 'login'));
  assert.equal(screen.getByTestId('picked').text, 'login');
  assert.ok(!there(screen, 'board-menu-openLink'));
  screen.press(screen.getByTestId('board-menu-link'));
  screen.type(screen.getByTestId('board-link-field'), 'https://example.com ');
  screen.press(screen.getByTestId('board-link-done'));
  await screen.settle();
  assert.equal(byId(source.getState().drawing, 'login').link, 'https://example.com');
  menuAt(screen, middleOf(screen, 'login'));
  screen.press(screen.getByTestId('board-menu-openLink'));
  assert.equal(screen.getByTestId('opened').text, 'login https://example.com');
  menuAt(screen, middleOf(screen, 'login'));
  screen.press(screen.getByTestId('board-menu-link'));
  screen.press(screen.getByTestId('board-link-remove'));
  await screen.settle();
  assert.equal(byId(source.getState().drawing, 'login').link, null);
  source.close();
});

test('a color of one’s own is typed, and what is no color is not taken', async () => {
  const source = await seeded();
  const screen = await open(source, broad);
  tap(screen, middleOf(screen, 'login'));
  screen.press(screen.getByTestId('board-style-panel-stroke-more'));
  const field = () => screen.getByTestId('board-style-panel-stroke-code');
  screen.type(field(), 'rose');
  screen.submit(field());
  await screen.settle();
  assert.equal(byId(source.getState().drawing, 'login').strokeColor, '#1e1e1e');
  screen.type(field(), 'C2F');
  screen.submit(field());
  await screen.settle();
  assert.equal(byId(source.getState().drawing, 'login').strokeColor, '#cc22ff');
  source.close();
});

const pageOf = (screenProps, extra = '') => linked => `import { sketch } from ${JSON.stringify(`${linked}/src/schema/index`)};
import { HuapingEditor, useHuapingNav } from ${JSON.stringify(`${linked}/src/HuapingEditor/HuapingEditor`)};
const plan = sketch().shape('near', 'rectangle', [0, 0, 100, 60], { text: 'Near' }).shape('far', 'rectangle', [9000, 0, 100, 60], { text: 'Far' }).drawing();
export function render() {
  const nav = useHuapingNav();
  return <page>${extra}<HuapingEditor defaultDrawing={plan} nav={nav} ${screenProps} data-testid="board" className="grow" /></page>;
}
`;

test('an app chooses the tools, adds buttons, and moves the view from code', async () => {
  const screen = await renderPage(pageOf(`tools={['pen', 'eraser']} hasZoomBar={false} toolbarActions={<text>Share</text>}`, `<button data-testid="go" onClick={() => nav.show(['far'])}><text>Go</text></button>`), { env: wide });
  layBoard(screen, 'board', at.width, at.height);
  assert.ok(['select', 'pen', 'eraser'].every(tool => there(screen, `board-tool-${tool}`)));
  assert.ok(!there(screen, 'board-tool-rectangle') && !there(screen, 'board-zoom'));
  assert.ok(screen.getByText('Share'));
  assert.ok(!texts(drawn(screen)).includes('Far') || middleOf(screen, 'far')[0] - middleOf(screen, 'near')[0] < at.width);
  screen.press(screen.getByTestId('go'));
  await screen.settle();
  const [x, y] = middleOf(screen, 'far');
  assert.ok(Math.abs(x - 500) < 80 && Math.abs(y - 350) < 80, `${x}, ${y} is the middle`);
});

test('a board that is only read follows the link that is pressed, and not one the paper is dragged by', async () => {
  const source = await seeded({ load: async () => ({ text: fileOf([{ ...shape('to', 'rectangle', 0, 0, 200, 100), link: 'https://example.com/a' }, shape('plain', 'rectangle', 400, 0, 200, 100)]), version: '1', readOnly: true }) });
  const screen = await renderPage(
    linked => `import { useLocal, useView } from '@lingxia/view';
import { HuapingEditor } from ${JSON.stringify(`${linked}/src/HuapingEditor/HuapingEditor`)};
export function render() {
  const { actions } = useView();
  const opened = useLocal('');
  return <page><text data-testid="opened">{opened.value}</text><HuapingEditor channel={actions.syncDrawing} drawingKey="flow" onLinkClick={(href, { elementId }) => opened.set(opened.value + href + ' of ' + elementId + ';')} data-testid="board" className="grow" /></page>;
}
`,
    { env: wide, channels: { syncDrawing: (params, channel) => source.serve(params, channel) } },
  );
  await screen.settle();
  layBoard(screen, 'board', at.width, at.height);
  const [x, y] = middleOf(screen, 'to');
  drag(screen, [x, y], [x + 60, y]);
  tap(screen, middleOf(screen, 'plain'));
  assert.equal(screen.getByTestId('opened').text ?? '', '');
  assert.equal(Math.round(middleOf(screen, 'to')[0] - x), 60);
  tap(screen, middleOf(screen, 'to'));
  await screen.settle();
  screen.press(screen.getByTestId('board-to'));
  await screen.settle();
  assert.equal(screen.getByTestId('opened').text, 'https://example.com/a of to;'.repeat(2));
  source.close();
});

test('with `readOnly` the drawing is shown and left as it is', async () => {
  const screen = await renderPage(pageOf('readOnly'), { env: wide });
  layBoard(screen, 'board', at.width, at.height);
  assert.ok(!there(screen, 'board-tool') && !there(screen, 'board-tool-select'));
  tap(screen, middleOf(screen, 'near'));
  assert.ok(!there(screen, 'board-selection'));
});

test('on a phone one row holds every tool, and typing leaves only the words and Done', async () => {
  const phone = { sizeClass: 'compact', pointer: 'coarse', viewport: { width: 360, height: 700 } };
  const source = await seeded();
  const screen = await open(source, phone);
  layBoard(screen, 'board', 360, 700);
  screen.press(screen.getByTestId('board-tool-shapes'));
  screen.press(screen.getByTestId('board-tool-diamond'));
  drag(screen, [60, 450], [160, 520], { pointerType: 'touch', width: 360 });
  await screen.settle();
  assert.equal(alive(source).at(-1).type, 'diamond');
  assert.ok(there(screen, 'board-selection'));
  screen.press(screen.getByTestId('board-selection-text'));
  assert.ok(there(screen, 'board-done') && !there(screen, 'board-tool') && !there(screen, 'board-selection'));
  screen.type(screen.getByTestId('board-text'), 'Ready?');
  screen.press(screen.getByTestId('board-done'));
  await screen.settle();
  assert.equal(alive(source).at(-1).originalText, 'Ready?');
  assert.ok(there(screen, 'board-tool'));
  layBoard(screen, 'board', 320, 560);
  assert.ok(!there(screen, 'board-tool-text'), 'the narrowest phone has it behind More');
  screen.press(screen.getByTestId('board-tool-more'));
  assert.ok(there(screen, 'board-tool-text'));
  // What the menu of the board has is here too: nobody finds a press that is held.
  for (const id of ['selectAll', 'find', 'fit']) assert.ok(there(screen, `board-menu-${id}`), id);
  screen.press(screen.getByTestId('board-menu-selectAll'));
  await screen.settle();
  assert.deepEqual([...source.getState().selectedIds], alive(source).filter(({ containerId }) => !containerId).map(({ id }) => id));
  source.close();
});

test('words that grow while they are typed stay above the keyboard', async () => {
  const source = await seeded();
  const screen = await open(source, { sizeClass: 'compact', pointer: 'coarse', viewport: { width: 390, height: 760 } });
  layBoard(screen, 'board', 390, 440);
  screen.press(screen.getByTestId('board-tool-text'));
  tap(screen, [100, 380], 1, { pointerType: 'touch' });
  const field = () => screen.getByTestId('board-text');
  screen.type(field(), 'One\nTwo\nThree\nFour\nFive\nSix');
  screen.layout(field(), { width: field().props.width, height: field().props.height });
  const { insetTop, height } = field().props;
  assert.ok(insetTop + height <= 440 - 24 + 1, `${insetTop + height} of 440`);
  source.close();
});

test('leaving says that the device keeps a draft, and does not when it could not', async () => {
  for (const isFull of [false, true]) {
    const kept = new Map();
    const storage = { get: async key => kept.get(key), set: async (key, value) => { if (isFull) throw new Error('full'); kept.set(key, value); }, remove: async key => void kept.delete(key), keys: async () => [...kept.keys()] };
    const source = await seeded({ storage, save: async () => ({ status: 'saved', version: '2' }) });
    const screen = await open(source);
    source.apply([{ op: 'delete', ids: ['arrow'] }]);
    await new Promise(resolve => setTimeout(resolve, 700));
    await screen.settle();
    screen.requestLeave('back');
    assert.ok(screen.getByText(isFull ? 'Leaving without saving will erase your unsaved changes.' : 'Your changes will stay on this device as a draft.'));
    screen.press(screen.getByTestId('board-leave-go'));
    await screen.settle();
    assert.equal(screen.takeRequests().filter(({ method }) => method === 'host.navigation.leave').length, 1);
    source.close();
  }
});

test('a drawing that nothing saves asks before it is left', async () => {
  const source = createHuapingSource({ key: 'flow' });
  await source.open();
  const screen = await open(source);
  screen.press(screen.getByTestId('board-tool-ellipse'));
  drag(screen, [300, 450], [420, 540]);
  await screen.settle();
  assert.equal(source.getState().saveStatus, 'dirty');
  screen.requestLeave('back');
  assert.ok(there(screen, 'board-leave'));
  assert.ok(screen.getByText('Leaving without saving will erase your unsaved changes.'));
  assert.equal(screen.takeRequests().filter(({ method }) => method === 'host.navigation.leave').length, 0);
  source.close();
});

test('on a dark page the colors to choose from look as they will be drawn', async () => {
  const source = await seeded();
  const inkOf = async appearance => {
    const screen = await open(source, { ...broad, appearance });
    tap(screen, middleOf(screen, 'login'));
    return JSON.stringify(one(screen, 'Ink').children.map(({ props }) => props));
  };
  const [light, dark] = [await inkOf('light'), await inkOf('dark')];
  assert.notEqual(light, dark);
  source.close();
});

/** What the person's keys do to the field that hears them for the board. */
test('the keyboard deletes, nudges, undoes and redoes what is selected', async () => {
  const source = await seeded();
  const screen = await open(source);
  const keys = keysOf(screen);
  tap(screen, middleOf(screen, 'login'));
  const { x, y } = byId(source.getState().drawing, 'login');
  keys.press('ArrowRight');
  keys.press('Shift+ArrowUp');
  // A busy page takes its time; the keys came one after another.
  await new Promise(resolve => setTimeout(resolve, 1200));
  keys.press('ArrowDown');
  await screen.settle();
  const moved = byId(source.getState().drawing, 'login');
  assert.deepEqual([moved.x - x, moved.y - y], [1, -9]);
  keys.press('Backspace');
  await screen.settle();
  assert.ok(!alive(source).some(({ id }) => id === 'login'));
  keys.undo();
  await screen.settle();
  assert.ok(alive(source).some(({ id }) => id === 'login'));
  keys.undo();
  await screen.settle();
  assert.deepEqual([byId(source.getState().drawing, 'login').x, byId(source.getState().drawing, 'login').y], [x, y], 'steps of one held key are one step back');
  keys.redo();
  await screen.settle();
  assert.equal(byId(source.getState().drawing, 'login').x, x + 1);
  source.close();
});

test('the system’s Copy takes the selection as a drawing, Cut removes it, and Paste brings it back', async () => {
  const source = await seeded();
  const screen = await open(source);
  const keys = keysOf(screen);
  tap(screen, middleOf(screen, 'login'));
  keys.copy();
  const [{ text: copied }] = screen.clipboard;
  assert.deepEqual(JSON.parse(copied).elements.map(({ id }) => id), ['login', 'login-text']);
  keys.cut();
  await screen.settle();
  assert.deepEqual(alive(source).map(({ id }) => id).sort(), ['arrow', 'session', 'session-text']);
  keys.copy();
  assert.equal(screen.clipboard.length, 2, 'nothing is left to copy');
  keys.paste({ text: copied });
  await screen.settle();
  assert.equal(alive(source).length, 5);
  keys.paste({ text: 'Only words' });
  await screen.settle();
  assert.equal(alive(source).at(-1).originalText, 'Only words');
  keys.selectAll();
  assert.ok(screen.getByText('4 selected'));
  source.close();
});

test('letters and digits pick tools, Escape lets go of them, and Enter opens the words', async () => {
  const source = await seeded();
  const screen = await open(source);
  const keys = keysOf(screen);
  const isOn = tool => screen.getByTestId(`board-tool-${tool}`).props.background === 'accent-soft';
  tap(screen, [500, 640]);
  keys.letter('r');
  assert.ok(isOn('rectangle'));
  keys.letter('4');
  assert.ok(isOn('ellipse'));
  keys.press('Escape');
  assert.ok(isOn('select'));
  tap(screen, middleOf(screen, 'login'));
  keys.press('Enter');
  assert.equal(screen.getByTestId('board-text').props.inputValue, 'Login');
  source.close();
});

test('a line is made click by click, and Escape ends it', async () => {
  const source = await seeded();
  const screen = await open(source);
  screen.press(screen.getByTestId('board-tool-line'));
  for (const point of [[200, 500], [300, 500], [300, 600]]) tap(screen, point);
  screen.pointer(surface(screen), { phase: 'hover', x: 400, y: 640, pointerType: 'mouse', ...at });
  assert.equal(alive(source).length, 5, 'nothing is kept before it ends');
  keysOf(screen).press('Escape');
  await screen.settle();
  const made = alive(source).at(-1);
  assert.equal(made.type, 'line');
  assert.equal(made.points.length, 3, 'where the pointer only hovered is not a point');
  assert.ok(screen.getByText('1 selected'));
  source.close();
});

test('a style row says when the selection does not agree, and sets it for all', async () => {
  const source = await seeded({ load: async () => ({ text: fileOf([shape('a', 'rectangle', 0, 0, 100, 60, { strokeColor: '#e03131', backgroundColor: '#ffc9c9' }), shape('b', 'rectangle', 200, 40, 100, 60, { strokeColor: '#1971c2', backgroundColor: '#ffc9c9' })]), version: '1' }) });
  const screen = await open(source, broad);
  tap(screen, middleOf(screen, 'a'));
  assert.equal(screen.queryAll(node => node.text === 'Mixed').length, 0);
  tap(screen, middleOf(screen, 'b'), 1, { shiftKey: true });
  assert.equal(screen.queryAll(node => node.text === 'Mixed').length, 1, 'the stroke, not the fill');
  screen.press(screen.getByTestId('board-style-panel-stroke-green'));
  screen.press(screen.getByTestId('board-style-panel-align-top'));
  await screen.settle();
  const [a, b] = alive(source);
  assert.deepEqual([a.strokeColor, b.strokeColor, a.y === b.y], ['#2f9e44', '#2f9e44', true]);
  source.close();
});

test('a board of middle width has every tool, and the style behind buttons at its side', async () => {
  const source = await seeded();
  const screen = await open(source, { ...wide, viewport: { width: 760, height: 700 } });
  assert.ok(['rectangle', 'frame', 'hand', 'keep'].every(name => there(screen, `board-tool-${name}`)));
  tap(screen, middleOf(screen, 'login'));
  assert.ok(there(screen, 'board-style-panel-fill') && !there(screen, 'board-style-panel-arrow'), 'only what a shape has a use for');
  source.close();
});

test('while words are typed their font can be chosen, and the field stays', async () => {
  const source = await seeded();
  const screen = await open(source, broad);
  tap(screen, middleOf(screen, 'login'), 2);
  screen.press(one(screen, 'Code'));
  assert.ok(there(screen, 'board-text'));
  screen.type(screen.getByTestId('board-text'), 'Login now');
  tap(screen, [800, 640]);
  await screen.settle();
  const label = byId(source.getState().drawing, 'login-text');
  assert.equal(label.originalText, 'Login now');
  assert.notEqual(label.fontFamily, byId(flow(), 'login-text').fontFamily);
  source.close();
});

test('a press on another shape while typing keeps the words and picks that shape', async () => {
  const source = await seeded();
  const screen = await open(source);
  tap(screen, middleOf(screen, 'login'), 2);
  screen.type(screen.getByTestId('board-text'), 'Login!');
  tap(screen, middleOf(screen, 'session'));
  await screen.settle();
  assert.equal(byId(source.getState().drawing, 'login-text').originalText, 'Login!');
  assert.deepEqual(source.getState().selectedIds, ['session']);
  source.close();
});

test('without a connection the last steps are taken back and brought again before they were sent', async () => {
  const source = await seeded();
  const { screen, cut } = await openCuttable(source);
  await cut();
  screen.press(screen.getByTestId('board-tool-ellipse'));
  drag(screen, [300, 450], [420, 540]);
  screen.press(screen.getByTestId('board-tool-diamond'));
  drag(screen, [500, 450], [620, 540]);
  screen.press(screen.getByTestId('board-undo'));
  screen.press(screen.getByTestId('board-undo'));
  assert.ok(!screen.getByTestId('board-undo').props.onClick, 'what Logic has cannot be taken back here');
  screen.press(screen.getByTestId('board-redo'));
  press(screen, 'Connect again');
  await screen.settle();
  assert.deepEqual(alive(source).slice(5).map(({ type }) => type), ['ellipse']);
  source.close();
});

test('a drawing that becomes one to read keeps the words being typed until they are let go', async () => {
  const screen = await renderPage(
    linked => `import { useLocal } from '@lingxia/view';
import { sketch } from ${JSON.stringify(`${linked}/src/schema/index`)};
import { HuapingEditor } from ${JSON.stringify(`${linked}/src/HuapingEditor/HuapingEditor`)};
const plan = sketch().shape('near', 'rectangle', [0, 0, 300, 160], { text: 'Near' }).drawing();
export function render() {
  const isRead = useLocal(false);
  return <page><button data-testid="read" onClick={() => isRead.set(true)}><text>Read</text></button><HuapingEditor defaultDrawing={plan} readOnly={isRead.value} data-testid="board" className="grow" /></page>;
}
`,
    { env: wide },
  );
  layBoard(screen, 'board', at.width, at.height);
  tap(screen, middleOf(screen, 'near'), 2);
  screen.type(screen.getByTestId('board-text'), 'Near by');
  screen.press(screen.getByTestId('read'));
  screen.blur(screen.getByTestId('board-text'));
  assert.equal(screen.getByTestId('board-text').props.inputValue, 'Near by');
  assert.ok(!there(screen, 'board-undo'));
  screen.key(screen.getByTestId('board-text'), 'Escape');
  assert.ok(!there(screen, 'board-text'));
});

test('a change that the app fails on is still drawn', async () => {
  const screen = await renderPage(pageOf(`onChange={() => { throw Error('too large'); }}`), { env: wide });
  layBoard(screen, 'board', at.width, at.height);
  screen.press(screen.getByTestId('board-tool-ellipse'));
  drag(screen, [300, 450], [420, 540]);
  assert.ok(screen.getByText('1 selected'));
  screen.press(screen.getByTestId('board-undo'));
  assert.ok(!there(screen, 'board-selection'));
});

test('a page drives the board with its own buttons and follows where it stands', async () => {
  const screen = await renderPage(
    pageOf('hasToolbar={false} defaultStyle={{ strokeColor: \'#e03131\' }}', `<text data-testid="state">{nav.state.tool + ' ' + nav.state.selectedIds.join()}</text>
<button data-testid="pen" onClick={() => nav.setTool('pen')}><text>Pen</text></button><button data-testid="pick" onClick={() => nav.select('near')}><text>Pick</text></button>`),
    { env: wide },
  );
  layBoard(screen, 'board', at.width, at.height);
  assert.ok(!there(screen, 'board-tool'));
  screen.press(screen.getByTestId('pen'));
  await screen.settle();
  assert.equal(screen.getByTestId('state').text, 'pen ');
  screen.press(screen.getByTestId('pick'));
  await screen.settle();
  assert.equal(screen.getByTestId('state').text, 'select near');
  assert.ok(screen.getByText('1 selected'));
});

test('words on the board are found and gone to, one after the other', async () => {
  const screen = await renderPage(pageOf(''), { env: wide });
  layBoard(screen, 'board', at.width, at.height);
  screen.command('Mod+F');
  screen.type(screen.getByTestId('board-find-words'), 'fAr');
  screen.press(screen.getByTestId('board-find-next'));
  assert.ok(screen.getByText('1 of 1'));
  const [x] = middleOf(screen, 'far');
  assert.ok(Math.abs(x - 500) < 80, `${x} is the middle`);
});

test('a drawing given as text is read, and one still on its way is waited for', async () => {
  const screen = await renderPage(
    linked => `import { useLocal } from '@lingxia/view';
import { HuapingEditor } from ${JSON.stringify(`${linked}/src/HuapingEditor/HuapingEditor`)};
export function render() {
  const text = useLocal<string | null>(null);
  return <page><button data-testid="come" onClick={() => text.set(${JSON.stringify(fileOf([shape('a', 'rectangle', 0, 0, 100, 60)]))})}><text>Come</text></button><HuapingEditor defaultDrawing={text.value} data-testid="board" className="grow" /></page>;
}
`,
    { env: wide },
  );
  assert.ok(!there(screen, 'board-surface'));
  screen.press(screen.getByTestId('come'));
  layBoard(screen, 'board', at.width, at.height);
  assert.ok(there(screen, 'board-a'));
});

test('a suggestion is gone through change by change, and only what is kept is taken', async () => {
  const source = await seeded();
  const screen = await open(source);
  const agent = reader(source, { id: 'a1', label: 'Lingxi' });
  const { drawing } = source.getState();
  agent.apply([...textOps(drawing, 'login', 'Welcome'), ...textOps(drawing, 'session', 'Token')]);
  await screen.settle();
  screen.press(screen.getByTestId('board-review-each'));
  assert.ok(screen.getByText('Change 1 of 2'));
  screen.press(screen.getByTestId('board-review-next'));
  screen.press(screen.getByTestId('board-review-keep'));
  screen.press(screen.getByTestId('board-review-finish'));
  await screen.settle();
  const now = source.getState().drawing;
  const words = [byId(now, 'login-text').originalText, byId(now, 'session-text').originalText];
  assert.equal(words.filter(word => ['Welcome', 'Token'].includes(word)).length, 1, words.join());
  source.close();
});

test('a rejected suggestion can be brought back', async () => {
  const source = await seeded();
  const screen = await open(source);
  reader(source, { id: 'a1', label: 'Lingxi' }).apply(textOps(source.getState().drawing, 'login', 'Welcome'));
  await screen.settle();
  screen.press(screen.getByTestId('board-suggestion-reject'));
  await screen.settle();
  screen.press(screen.getByTestId('board-reopen'));
  await screen.settle();
  assert.ok(screen.getByText('Lingxi suggests a change'));
  source.close();
});

test('a lost connection comes back by itself', async () => {
  const source = await seeded();
  const { screen, cut } = await openCuttable(source);
  await cut();
  assert.ok(screen.getByTestId('board-lost'));
  screen.press(screen.getByTestId('board-tool-ellipse'));
  drag(screen, [100, 500], [180, 560]);
  screen.advance(2_500);
  await screen.settle();
  assert.equal(screen.queryAll(node => node.testId === 'board-lost').length, 0);
  assert.equal(alive(source).filter(({ type }) => type === 'ellipse').length, 1 + flow().elements.filter(({ type }) => type === 'ellipse').length);
  source.close();
});

test('steps of the arrow keys on two shapes are two steps back', async () => {
  const source = await seeded();
  const screen = await open(source);
  const keys = keysOf(screen);
  const at = id => byId(source.getState().drawing, id).y;
  const [login, session] = [at('login'), at('session')];
  tap(screen, middleOf(screen, 'login'));
  keys.press('ArrowDown');
  tap(screen, middleOf(screen, 'session'));
  keys.press('ArrowDown');
  await screen.settle();
  assert.deepEqual([at('login'), at('session')], [login + 1, session + 1]);
  screen.press(screen.getByTestId('board-undo'));
  await screen.settle();
  assert.deepEqual([at('login'), at('session')], [login + 1, session]);
  source.close();
});

test('a board whose title is not there yet has its own name', async () => {
  const source = await seeded();
  const screen = await renderPage(
    linked => `import { useView } from '@lingxia/view';
import { HuapingEditor } from ${JSON.stringify(`${linked}/src/HuapingEditor/HuapingEditor`)};
export function render() {
  const { actions } = useView();
  return <page><HuapingEditor channel={actions.syncDrawing} drawingKey="flow" label="" data-testid="board" className="grow" /></page>;
}
`,
    { env: wide, channels: { syncDrawing: (params, channel) => source.serve(params, channel) } },
  );
  await screen.settle();
  assert.ok(screen.getByTestId('board-surface').props.ariaLabel);
  source.close();
});

test('what the page asks itself the editor does not ask, but still says that it waits', async () => {
  const asks = async props => {
    const source = await seeded({ save: async () => ({ status: 'conflict' }) });
    source.apply([{ op: 'update', id: 'login', set: { x: 40 } }]);
    await source.save();
    assert.deepEqual(source.getState().waiting.map(({ kind }) => kind), ['conflict']);
    const screen = await open(source, wide, {}, props);
    const seen = [screen.queryAll(({ testId }) => testId === 'board-conflict-mine').length > 0, screen.queryAll(({ text, props }) => [text, props.ariaLabel].includes('Waiting for your answer')).length > 0];
    source.close();
    return seen;
  };
  assert.deepEqual(await asks(''), [true, false]);
  assert.deepEqual(await asks('appAsks={["conflict"]}'), [false, true]);
  assert.deepEqual(await asks('appAsks={["suggestion"]}'), [true, false]);
});
