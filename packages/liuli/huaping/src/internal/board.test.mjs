import { test } from 'node:test';
import assert from 'node:assert/strict';
import { MAX_ZOOM, MIN_ZOOM, fitted, kept, layerOrigin, onDrawing, onScreen, panned, settledCamera, sheetPlacement, visibleBox, zoomStep, zoomedAt } from './camera.ts';
import { MarkedOutlines, paintOutlines, suggestionOutlines } from '../HuapingEditor/outlines.ts';
import { cornersOf, holds, rotated } from '../geometry/box.ts';
import { variableOutline } from '../draw/freehand.ts';
import { TILE, TileBook, layersOf } from './tiles.ts';
import { bytesOf, messagesOf } from './messages.ts';
import { keyOf } from './names.ts';
import { paintPlaced } from './paintPlaced.ts';
import { paintTiny } from '../draw/paint.ts';
import { ShapeCache } from '../draw/shape.ts';
import { newLinear, newStroke, newText } from '../edit/create.ts';
import { alive, at, drag, fileOf, keysOf, middleOf, tap, wide } from '../testing/board.mjs';
import { layBoard, renderPage } from '../testing/harness.mjs';
import { byId, flow, run, shape } from '../testing/make.mjs';
import { applyOps, emptyDrawing, sketch } from '../schema/index.ts';
import { reshapeOps } from '../edit/edit.ts';
import { createHuapingSources } from '../source/sources.ts';

const size = { width: 800, height: 600 };
const near = (a, b) => assert.ok(Math.abs(a - b) < 1e-6, `${a} is not ${b}`);
const nobody = new Set();

test('zooming keeps the point under the fingers where it is, within the zoom limits', () => {
  const camera = fitted({ x: 10, y: 20, width: 300, height: 100 }, size);
  const point = onDrawing(camera, 500, 120);
  for (const factor of [1.3, 0.4, 100, 0.001]) {
    const next = zoomedAt(camera, 500, 120, factor);
    onScreen(next, point).forEach((value, i) => near(value, [500, 120][i]));
    assert.ok(next.zoom <= MAX_ZOOM && next.zoom >= MIN_ZOOM);
  }
});

test('a carried sheet keeps every visible corner and places its tiles around the same pivot', () => {
  const camera = { x: -9100, y: 7550, zoom: 1.75, drawnAt: 2 };
  const by = [200, -400];
  for (const [scale, angle] of [[0.6, 0], [1, 1.7], [1, -0.4]]) {
    const layer = sheetPlacement(camera, size, 1, by, scale, angle);
    for (const corner of cornersOf({ x: 0, y: 0, ...size })) {
      const point = rotated(onDrawing(camera, ...corner).map((n, i) => (n - by[i]) / scale), [0, 0], -angle);
      assert.ok(holds(layer.view, point));
      const tile = point.map((n, i) => (n * camera.drawnAt - layer.at[i]) * layer.scale);
      rotated(tile, [0, 0], angle).forEach((n, i) => near(n + layer.translate[i], corner[i]));
    }
  }
});

test('panning reuses visible paths and looks up marks again only when the marks or drawing change', () => {
  let reads = 0;
  const watched = (id, x) => ({ ...shape(id, 'ellipse', x, 100, 80, 60), get id() { reads++; return id; } });
  const a = watched('a', 80);
  const b = watched('b', 1100);
  const drawing = { elements: [a, b] };
  const ghost = { put: [a, b], gone: [], altered: new Set(), replaced: new Set() };
  const suggestion = suggestionOutlines(drawing, ghost);
  const cache = new MarkedOutlines();
  const marks = ['a', 'b'];
  const paint = (x, zoom = 1) => {
    const at = { x, y: 0, zoom };
    const drawn = [];
    const ctx = { save() {}, restore() {}, translate() {}, scale() {}, setLineDash() {}, stroke(path) { drawn.push(path); } };
    paintOutlines(ctx, at, visibleBox(at, size), suggestion, cache.forDrawing(drawing, marks));
    return drawn;
  };
  const [first, marked] = paint(0);
  assert.ok(first);
  assert.equal(marked, first);
  assert.equal(suggestion.fresh[1].path, undefined);
  reads = 0;
  const again = paint(-10);
  assert.equal(again.length, 2);
  assert.equal(again[0], first);
  const [second] = paint(-940);
  assert.notEqual(second, first);
  assert.equal(paint(0)[0], first);
  assert.equal(reads, 0);
  assert.notEqual(paint(0, 2)[0], first);
  assert.equal(cache.forDrawing(drawing, ['b'])[0].element, b);
  assert.equal(cache.forDrawing({ elements: [a] }, marks).length, 1);
});

test('the moving tip follows the same curves and pressure as a stroke drawn from scratch', () => {
  for (const pen of [false, true]) {
    const trail = {};
    const points = [];
    const pressures = pen ? [] : null;
    for (let i = 0; i < 160; i++) {
      points.push([i * 0.9, Math.sin(i * 0.3) * (i % 43)]);
      pressures?.push((i % 7) / 7);
      const partial = variableOutline(points, pressures, 8.5, 0.2, trail);
      assert.deepEqual(partial, variableOutline(points, pressures, 8.5, 0.2));
    }
    const first = trail.sides.left[0];
    points.push([150, 120]);
    pressures?.push(0.2);
    variableOutline(points, pressures, 8.5, 0.2, trail);
    assert.equal(trail.sides.left[0], first);
  }
});

test('tiles are stretched for a small zoom and drawn again for a large one or at rest', () => {
  const camera = fitted(null, size);
  assert.equal(zoomedAt(camera, 0, 0, 1.4).drawnAt, 1);
  assert.equal(zoomedAt(camera, 0, 0, 2).drawnAt, 2);
  assert.equal(settledCamera(zoomedAt(camera, 0, 0, 1.4)).drawnAt, 1.4);
});

test('a drawing fits whole and centered, and a small one is not blown up', () => {
  const wide = { x: -500, y: 40, width: 4000, height: 200 };
  const camera = fitted(wide, size);
  const [left, right] = [onScreen(camera, [-500, 140])[0], onScreen(camera, [3500, 140])[0]];
  assert.ok(left >= 0 && right <= 800);
  near(left, 800 - right);
  assert.equal(fitted({ x: 0, y: 0, width: 10, height: 10 }, size).zoom, 1);
});

test('a reader cannot lose the drawing off the edge', () => {
  const box = { x: 0, y: 0, width: 400, height: 300 };
  const far = kept(panned(fitted(box, size), 9000, -9000), box, size);
  const [x, y] = onScreen(far, [0, 300]);
  assert.ok(x < 800 && y > 0);
});

test('zoom buttons land on round steps and stop at the ends', () => {
  assert.equal(zoomStep(0.94, 1), 1);
  assert.equal(zoomStep(1, -1), 0.75);
  assert.equal(zoomStep(10, 1), 10);
});

test('an element is on every tile it touches, and a change redraws only its own tiles', () => {
  const far = shape('far', 'rectangle', TILE * 3 + 20, 0, 50, 50);
  const wide = shape('wide', 'rectangle', TILE - 60, 10, 120, 40);
  const book = new TileBook();
  const view = { x: 0, y: 0, width: TILE * 4 - 1, height: TILE - 1 };
  const input = { elements: [wide, far], hidden: nobody, faded: nobody, zoom: 1, view };
  const before = book.tilesFor(input);
  assert.deepEqual(before.map(({ key }) => key).sort(), ['0,0', '1,0', '3,0']);
  const after = book.tilesFor({ ...input, elements: [{ ...wide, strokeColor: '#e03131' }, far] });
  const tile = (tiles, key) => tiles.find(each => each.key === key);
  assert.notEqual(tile(after, '0,0').placed, tile(before, '0,0').placed);
  assert.equal(tile(after, '3,0'), tile(before, '3,0'));
  assert.equal(tile(book.tilesFor({ ...input, hidden: new Set(['far']) }), '3,0'), undefined);
});

test('an arrow is drawn again when its label changes', () => {
  const drawing = flow();
  const book = new TileBook();
  const input = { elements: drawing.elements, hidden: nobody, faded: nobody, zoom: 1, view: { x: 0, y: 0, width: 500, height: 200 } };
  const [first] = book.tilesFor(input);
  const { placed } = first;
  assert.ok(placed.length >= 5);
  assert.equal(book.tilesFor({ ...input, elements: [...drawing.elements] })[0].placed, placed, 'a new list of the same elements changes nothing');
});

test('a crowded tile is several canvases deep and keeps the drawing order', () => {
  const cache = new ShapeCache();
  const placed = Array.from({ length: 400 }, (_, i) => ({ element: { ...shape(`s${i}`, 'rectangle', i, 0, 300, 300, { backgroundColor: '#a5d8ff', fillStyle: 'cross-hatch' }), seed: i + 1 }, around: {} }));
  const layers = layersOf(placed, 1, cache);
  assert.ok(layers.length > 1);
  assert.deepEqual(layers.flat(), placed);
  assert.equal(layersOf(placed, 0.05, cache).length, 1, 'from afar its hatching is left out');
});

/** A context that keeps the names of what is called on it. */
const recorder = () => {
  const calls = [];
  return { calls, ctx: new Proxy({}, { get: (_, name) => (...args) => void calls.push([name, ...args]), set: () => true }) };
};
const look = { isDark: false };

test('no canvas is asked for more steps of painting than one may record', () => {
  const cache = new ShapeCache();
  const placed = Array.from({ length: 3000 }, (_, i) => ({ element: { ...shape(`s${i}`, 'rectangle', i, 0, 160, 80, { roundness: { type: 3 } }), seed: i + 1 }, around: {} }));
  const most = 65_536;
  for (const layer of layersOf(placed, 1, cache)) {
    const steps = layer.reduce((sum, { element }) => sum + cache.piecesOf(element).reduce((all, { path }) => all + path.length, 0), 0);
    assert.ok(steps < most, `${steps}`);
  }
  for (const layer of layersOf(placed, 0.1, cache)) {
    const { ctx, calls } = recorder();
    paintPlaced(ctx, layer, 0.1, look, cache, new Map());
    // Few for each: a preview of thousands holds the page up as long as this takes.
    assert.ok(calls.length < most && calls.length <= layer.length * 8, `${calls.length} for ${layer.length}`);
  }
});

test('from afar each kind keeps its form, a turned one its angle and an arrow its head', () => {
  const traced = element => {
    const { ctx, calls } = recorder();
    paintTiny(ctx, element, look, 0.05);
    return calls.map(([name]) => name).join(' ');
  };
  const box = [0, 0, 160, 80];
  assert.match(traced(shape('a', 'rectangle', ...box)), /^beginPath roundRect .*stroke$/);
  assert.match(traced(shape('b', 'ellipse', ...box)), /^beginPath ellipse .*stroke$/);
  assert.match(traced(shape('c', 'diamond', ...box)), /^beginPath moveTo( lineTo){3,} closePath .*stroke$/);
  assert.match(traced({ ...shape('d', 'rectangle', ...box), angle: 1 }), /^translate rotate translate beginPath roundRect/);
  const drawing = sketch().arrow('to', [0, 0], [200, 0]).line('line', [[0, 0], [200, 0]]).drawing();
  const [arrow, line] = drawing.elements;
  assert.equal(traced(line), 'beginPath moveTo lineTo stroke');
  assert.equal(traced(arrow), 'beginPath moveTo lineTo moveTo lineTo lineTo stroke');
});

test('small handwriting is drawn with the pen, and a small box by hand, until they are far away', () => {
  const cache = new ShapeCache();
  const painted = (element, zoom, around = {}) => {
    const calls = [];
    const set = {};
    const ctx = new Proxy({}, { get: (_, name) => (...args) => void calls.push([name, ...args]), set: (_, name, value) => { set[name] = value; return true; } });
    paintPlaced(ctx, [{ element, around }], zoom, { ...look, paper: '#ffffff', fonts: {} }, cache, new Map());
    return { names: calls.map(([name]) => name), calls, set };
  };
  const letter = { ...newStroke(Array.from({ length: 30 }, (_, i) => [8 * Math.cos(i / 5), 8 * Math.sin(i / 5)]), []), id: 'o' };
  const box = shape('box', 'rectangle', 0, 0, 20, 20);
  for (const zoom of [2, 1, 0.6]) {
    // A pen's outline is filled; from afar its middle is stroked.
    assert.deepEqual(painted(letter, zoom).names.filter(name => name === 'fill' || name === 'stroke'), ['fill'], `at ${zoom}`);
    assert.ok(!painted(box, zoom).names.includes('roundRect'), `at ${zoom}`);
  }
  assert.ok(painted(box, 0.3).names.includes('roundRect'));
  const dot = { ...newStroke([[5, 5], [5.0001, 5.0001]], []), id: 'dot' };
  const { set } = painted(dot, 0.2);
  assert.equal(set.lineCap, 'round', 'or a dot has no size');
  assert.ok(set.lineWidth > dot.strokeWidth * 2, 'about as wide as the pen draws it');
});

test('from afar turned words stand as they are turned, and a frame still cuts off what is outside of it', () => {
  const { ctx, calls } = recorder();
  const words = { ...newText('Turned', { x: 200, y: 60 }, {}, null), id: 't', width: 400, height: 25, fontSize: 20, lineHeight: 1.25, angle: Math.PI / 2, opacity: 100 };
  const frame = { ...shape('f', 'frame', 0, 0, 300, 200), opacity: 0 };
  paintTiny(ctx, words, look, 0.1);
  assert.ok(calls.some(([name, angle]) => name === 'rotate' && angle === Math.PI / 2));
  assert.ok(!calls.some(([name]) => name === 'clip'));
  calls.length = 0;
  paintTiny(ctx, words, look, 0.1, { frame });
  assert.deepEqual(calls, [], 'an unseen frame hides what is in it');
  paintTiny(ctx, words, look, 0.1, { frame: { ...frame, opacity: 50 } });
  assert.deepEqual(calls.slice(0, 3), [['beginPath'], ['rect', 0, 0, 300, 200], ['clip']]);
});

test('bytes are counted as UTF-8', () => {
  for (const text of ['abc', 'é', '画屏', '👍🏽 ok']) assert.equal(bytesOf(text), Buffer.byteLength(JSON.stringify(text)));
});

test('a large batch goes ahead in pieces that each fit a message and join to the same', () => {
  const pictures = { small: 'data:,x', photo: `data:image/png;base64,${'A'.repeat(200_000)}`, drawn: `data:image/svg+xml,<svg>${'"画👍🏽'.repeat(20_000)}</svg>` };
  const files = Object.fromEntries(Object.entries(pictures).map(([id, dataURL]) => [id, { id, mimeType: 'image/png', dataURL, created: 1 }]));
  const stroke = { ...newStroke(Array.from({ length: 1500 }, (_, k) => [k * 3.37, Math.sin(k) * 40]), []), id: 'p' };
  const ops = [{ op: 'add-files', files }, { op: 'add', elements: [stroke] }, { op: 'delete', ids: Array.from({ length: 4000 }, (_, i) => `element-number-${i}`) }];
  const messages = [...messagesOf({ t: 'ops', id: 'b', step: 's', at: 1, ops })];
  // As it goes over the channel, where half of a surrogate pair would be lost.
  const carried = messages.map(message => JSON.parse(Buffer.from(JSON.stringify(message)).toString().replace(/\\ud[89a-f]../g, '?')));
  for (const message of messages) assert.ok(bytesOf(message) < 65_536);
  assert.deepEqual(messages.at(-1), { t: 'ops', id: 'b', step: 's', at: 1, ops: [] });
  assert.deepEqual(JSON.parse(carried.slice(0, -1).map(({ data }) => data).join('')), JSON.parse(JSON.stringify(ops)));
  const short = { t: 'ops', id: 'c', step: 's', at: 1, ops: [{ op: 'delete', ids: ['p'] }] };
  assert.deepEqual([...messagesOf(short)], [short]);
});

test('a layer’s zero stays near the screen wherever the drawing is', () => {
  for (const zoom of [0.1, 1, 10])
    for (const x of [-9_000_000, -20_000, 0, 20_000, 9_000_000]) {
      const camera = { x, y: -x, zoom, drawnAt: zoom / 1.7 };
      const { at, translate } = layerOrigin(camera);
      for (const by of translate) assert.ok(Math.abs(by) < 16_384, `${by}`);
      near(translate[0] - at[0] * 1.7, x);
    }
});

test('an arrowhead and a pressed pen line are drawn on every tile they reach', () => {
  const pen = { ...newStroke([[10, TILE - 6], [200, TILE - 6]], [1, 1]), id: 'pen', strokeWidth: 4 };
  const arrow = { ...newLinear('arrow', [[10, TILE * 2 - 5], [200, TILE * 2 - 5]]), id: 'arrow' };
  const tiles = new TileBook().tilesFor({ elements: [pen, arrow], hidden: nobody, faded: nobody, zoom: 1, view: { x: 0, y: 0, width: TILE - 1, height: TILE * 3 - 1 } });
  const on = key => tiles.find(tile => tile.key === key).placed.map(({ element }) => element.id);
  assert.deepEqual([on('0,0'), on('0,1'), on('0,2')], [['pen'], ['pen', 'arrow'], ['arrow']]);
});

test('texts are spread over canvases by what one may hold, and a very long one by its lines', () => {
  const text = (id, words) => ({ ...newText(words, { x: 0, y: 0 }), id });
  const placed = [...Array.from({ length: 300 }, (_, i) => text(`t${i}`, '画'.repeat(100))), text('long', Array.from({ length: 300 }, (_, i) => `${i}${'字'.repeat(100)}`).join('\n')), text('line', '长'.repeat(30_000))].map(element => ({ element, around: {} }));
  const layers = layersOf(placed, 1, new ShapeCache());
  for (const layer of layers) assert.ok(layer.reduce((sum, { element }) => sum + bytesOf(element.text), 0) < 65_536);
  const shown = layers.flat().filter(({ element }) => element.id === 'long').flatMap(({ element }) => element.text.split('\n').map((line, i) => [i, line])).filter(([, line]) => line);
  assert.deepEqual(shown.map(([i, line]) => line.startsWith(String(i))), Array(300).fill(true));
  assert.equal(new Set(layers.flat().map(({ element }) => element.id)).size, 302);
});

/** A page over two drawings; `line` holds back what Logic says while `isSlow`, and `cut` ends it. */
async function twoDrawings(body) {
  const files = { a: fileOf(flow().elements), b: fileOf([shape('other', 'rectangle', 0, 0, 90, 90)]) };
  const sources = createHuapingSources(key => ({ load: async () => ({ text: files[key], version: '1' }) }));
  const line = { isSlow: false, held: [], live: null };
  const screen = await renderPage(
    linked => `import { useLocal, useView } from '@lingxia/view';
import { HuapingEditor } from ${JSON.stringify(`${linked}/src/HuapingEditor/HuapingEditor`)};
import { useDrawing } from ${JSON.stringify(`${linked}/src/internal/useDrawing`)};
export function render() {
  const { actions } = useView();
  const key = useLocal('a');
  ${body}
}
`,
    {
      env: wide,
      channels: {
        syncDrawing: (params, channel) => {
          line.live = channel;
          sources.serve(params, { closed: channel.closed, close: error => channel.close(error), onData: handler => channel.onData(handler), send: message => void (line.isSlow ? line.held.push(() => channel.send(message)) : channel.send(message)) });
        },
      },
    },
  );
  await screen.settle();
  const catchUp = async () => {
    for (let i = 0; i < 100 && line.held.length; i++) {
      for (const say of line.held.splice(0)) say();
      await screen.settle();
    }
    line.isSlow = false;
  };
  return { screen, line, catchUp, source: await sources.open('a') };
}

const editors = `return <page><button aria-label="Other" data-testid="other" keepFocus onClick={() => key.set(key.value === 'a' ? 'b' : 'a')} />
  <HuapingEditor channel={actions.syncDrawing} drawingKey={key.value} data-testid="board" className="grow" /></page>;`;

test('what was drawn without Logic, and the words still being typed, reach their drawing though the page shows another by then', async () => {
  const { screen, line, source } = await twoDrawings(editors);
  const other = async () => {
    screen.press(screen.getByTestId('other'));
    await screen.settle();
    layBoard(screen, 'board', at.width, at.height);
  };
  layBoard(screen, 'board', at.width, at.height);
  tap(screen, middleOf(screen, 'login'), 2);
  screen.type(screen.getByTestId('board-text'), 'Sign in');
  await other();
  assert.equal(byId(source.getState().drawing, 'login-text').originalText, 'Sign in', 'typed words go before the board does');
  await other();
  line.live.close({ code: 'E_NETWORK', message: 'gone' });
  await screen.settle();
  screen.press(screen.getByTestId('board-tool-ellipse'));
  drag(screen, [300, 450], [420, 540]);
  for (let i = 0; i < 2; i++) {
    await other();
    assert.deepEqual(alive(source).slice(5).map(({ type }) => type), ['ellipse'], 'once');
  }
});

test('what a drawing does not take any more is told on the board that shows another by then', async () => {
  const { screen, line, source } = await twoDrawings(editors);
  layBoard(screen, 'board', at.width, at.height);
  line.live.close({ code: 'E_NETWORK', message: 'gone' });
  await screen.settle();
  drag(screen, middleOf(screen, 'login'), [500, 500]);
  source.edit(plan => plan.remove('login'));
  screen.press(screen.getByTestId('other'));
  await screen.settle();
  assert.equal(screen.queryAll(node => node.testId === 'board-problem').length, 1);
});

test('a drawing the page holds gives back every bond on undo: of another kind, of a new frame, of an arrow led elsewhere', async () => {
  const first = sketch(flow()).frame('area', 'Area', { around: ['login'] }).drawing();
  const { endBinding } = byId(first, 'arrow');
  const changes = [
    reshapeOps(first, ['login', 'session'], 'ellipse'),
    sketch(first).frame('inner', 'Inner', { around: ['login'] }).ops(),
    [{ op: 'add', elements: [shape('new', 'rectangle', 400, 300, 90, 90)] }, { op: 'update', id: 'arrow', set: { endBinding: { ...endBinding, elementId: 'new' } } }],
  ].map(ops => ops.map(({ version, ...op }) => op));
  const screen = await renderPage(linked => `import { usePageDrawing } from ${JSON.stringify(`${linked}/src/internal/usePageDrawing`)};
const first = ${JSON.stringify(fileOf(first.elements))};
const changes = ${JSON.stringify(changes)};
export function render() {
  const live = usePageDrawing(first);
  return <page>
    {changes.map((ops, i) => <button key={i} aria-label="Change" data-testid={'change-' + i} onClick={() => live.commit(ops)} />)}
    {['undo', 'redo'].map(t => <button key={t} aria-label={t} data-testid={t} onClick={() => live.say({ t })} />)}
    <text data-testid="bonds">{JSON.stringify(live.drawing.elements.map(({ id, type, frameId, containerId, startBinding, endBinding, boundElements }) => [id, type, frameId, containerId, startBinding?.elementId, endBinding?.elementId, boundElements.map(each => each.id)]))}</text>
    <text data-testid="problem">{live.problem?.message ?? ''}</text>
  </page>;
}
`, { env: wide });
  const press = async id => {
    screen.press(screen.getByTestId(id));
    await screen.settle();
    assert.equal(screen.getByTestId('problem').text, '');
    return screen.getByTestId('bonds').text;
  };
  const before = screen.getByTestId('bonds').text;
  for (const i of changes.keys()) {
    const after = await press(`change-${i}`);
    assert.notEqual(after, before);
    assert.equal(await press('undo'), before);
    assert.equal(await press('redo'), after);
    assert.equal(await press('undo'), before);
  }
});

const hands = `const live = useDrawing(actions.syncDrawing, 'a', 'editor');
  const add = (id, more = {}) => live.commit([{ op: 'add', elements: [{ ...live.now().elements[0], boundElements: null, ...more, id }] }], id);
  return <page>
    <button aria-label="Many" data-testid="many" onClick={() => { for (let i = 0; i < 40; i++) add('many-' + i); }} />
    <button aria-label="Last" data-testid="last" onClick={() => add('last')} />
    <button aria-label="Undo" data-testid="undo" onClick={() => live.say({ t: 'undo' })} />
    <button aria-label="Redo" data-testid="redo" onClick={() => live.say({ t: 'redo' })} />
    <button aria-label="Nowhere" data-testid="nowhere" onClick={() => live.say({ t: 'pick-image', x: new Map(), y: 0, most: 100, files: [] })} />
    <button aria-label="Retry" data-testid="retry" onClick={() => void live.retry()} />
    <text data-testid="redo-state">{String(live.state?.canRedo)}</text>
    <button aria-label="Long" data-testid="long" onClick={() => live.say({ t: 'review', id: 's', answer: 'accept', only: Array.from({ length: 5000 }, (_, i) => 'element-number-' + i) })} />
    <text data-testid="problem">{live.problem ? live.problem.code : ''}</text>
  </page>;`;

test('a picture that is too large to be handed over holds up what comes after it only as long as it is there', async () => {
  const { drawing } = applyOps(emptyDrawing(), [{ op: 'add', elements: Array.from({ length: 140 }, (_, i) => shape(`s${i}`, 'rectangle', i * 10, 0, 90, 60)) }]);
  const huge = sketch(drawing).image('huge', { id: 'pixels', mimeType: 'image/png', dataUrl: `data:image/png;base64,${'A'.repeat(70_000)}`, width: 60, height: 40 }, [0, 200, 60, 40]).drawing();
  const steps = [
    [{ op: 'add', elements: drawing.elements }, { op: 'add-files', files: huge.files }, { op: 'add', elements: huge.elements.slice(-1) }],
    [{ op: 'delete', ids: ['huge'] }],
    [{ op: 'add', elements: [shape('after', 'ellipse', 0, 400, 80, 60)] }],
  ];
  const screen = await renderPage(linked => `import { usePageDrawing } from ${JSON.stringify(`${linked}/src/internal/usePageDrawing`)};
import { applyOps, emptyDrawing } from ${JSON.stringify(`${linked}/src/schema/index`)};
import { useLocal } from '@lingxia/view';
const steps = ${JSON.stringify(steps)};
const first = emptyDrawing();
let kept = first;
export function render() {
  const has = useLocal('');
  const live = usePageDrawing(first, { onOps: async ops => {
    kept = applyOps(kept, ops as any, { lenient: true }).drawing;
    has.set(kept.elements.length + ' ' + kept.elements.at(-1)?.id);
  } });
  return <page>
    {steps.map((ops, i) => <button key={i} aria-label="Change" data-testid={'change-' + i} onClick={() => live.commit(ops as any)} />)}
    <text data-testid="status">{live.state.saveStatus + (live.hasUnsent ? ' and more' : '')}</text>
    <text data-testid="has">{has.value}</text>
  </page>;
}
`, { env: wide });
  const after = async id => {
    screen.press(screen.getByTestId(id));
    for (let i = 0; i < 6; i++) await screen.settle();
    return ['status', 'has'].map(each => screen.getByTestId(each).text);
  };
  assert.equal((await after('change-0'))[0], 'failed and more');
  assert.equal((await after('change-1'))[0], 'saved');
  assert.deepEqual(await after('change-2'), ['saved', '141 after']);
});

test('a change that changes nothing is no step, and what the app gets of a repaired file is saved as it was drawn', async () => {
  const first = fileOf([{ ...shape('a', 'rectangle', 0, 0, 120, 60), strokeColor: 7 }]);
  const color = strokeColor => [{ op: 'update', id: 'a', set: { strokeColor } }];
  const screen = await renderPage(linked => `import { usePageDrawing } from ${JSON.stringify(`${linked}/src/internal/usePageDrawing`)};
import { applyOps, parseDrawing, serializeDrawing } from ${JSON.stringify(`${linked}/src/schema/index`)};
import { useLocal } from '@lingxia/view';
const first = ${JSON.stringify(first)};
const steps = ${JSON.stringify([color('#e03131'), color('#1971c2'), [{ op: 'background', color: '#ffffff' }], color('#1e1e1e')])};
let kept = parseDrawing(first).drawing;
export function render() {
  const saved = useLocal('');
  const live = usePageDrawing(first, { onOps: ops => {
    kept = applyOps(kept, ops, { lenient: true }).drawing;
    saved.set(String(JSON.parse(serializeDrawing(kept)).elements[0].strokeColor));
  } });
  return <page>
    {steps.map((ops, i) => <button key={i} aria-label="Change" data-testid={'change-' + i} onClick={() => live.commit(ops)} />)}
    {['undo', 'redo'].map(t => <button key={t} aria-label={t} data-testid={t} onClick={() => live.say({ t })} />)}
    <text data-testid="color">{live.drawing.elements[0].strokeColor}</text>
    <text data-testid="can">{[live.state.canUndo, live.state.canRedo].join()}</text>
    <text data-testid="saved">{saved.value}</text>
  </page>;
}
`, { env: wide });
  const press = async id => {
    screen.press(screen.getByTestId(id));
    await screen.settle();
    return ['color', 'can', 'saved'].map(each => screen.getByTestId(each).text);
  };
  await press('change-0');
  await press('change-1');
  assert.deepEqual(await press('undo'), ['#e03131', 'true,true', '#e03131']);
  assert.deepEqual(await press('change-2'), ['#e03131', 'true,true', '#e03131']);
  assert.deepEqual(await press('change-3'), ['#1e1e1e', 'true,false', '#1e1e1e'], 'the default is what was chosen, not what could not be read');
  await press('undo');
  assert.deepEqual(await press('undo'), ['#1e1e1e', 'false,true', '7'], 'with every change taken back the file is as it was');
  assert.deepEqual(await press('redo'), ['#e03131', 'true,true', '#e03131']);
});

test('an undo takes back what was drawn before it, however much waits for an answer', async () => {
  const { screen, line, catchUp, source } = await twoDrawings(hands);
  line.isSlow = true;
  for (const id of ['many', 'undo', 'last']) screen.press(screen.getByTestId(id));
  await catchUp();
  const ids = alive(source).map(({ id }) => id).slice(5);
  assert.deepEqual([ids.length, ids.at(-2), ids.at(-1)], [40, 'many-38', 'last']);
});

test('what is too long for a message is told, and holds up nothing that is said after it', async () => {
  const { screen, source } = await twoDrawings(hands);
  screen.press(screen.getByTestId('last'));
  screen.press(screen.getByTestId('long'));
  await screen.settle();
  assert.equal(screen.getByTestId('problem').text, 'BAD_OP');
  screen.press(screen.getByTestId('undo'));
  await screen.settle();
  assert.equal(alive(source).length, 5);
});

test('what no message can hold is told, and holds up nothing that is said after it', async () => {
  const { screen, source } = await twoDrawings(hands);
  screen.press(screen.getByTestId('nowhere'));
  await screen.settle();
  assert.equal(screen.getByTestId('problem').text, 'BAD_OP');
  screen.press(screen.getByTestId('last'));
  await screen.settle();
  assert.equal(alive(source).at(-1).id, 'last');
});

test('what was taken back without Logic can be brought back once it is there again, after what was taken back since', async () => {
  const { screen, line, source } = await twoDrawings(hands);
  const press = async id => {
    screen.press(screen.getByTestId(id));
    await screen.settle();
  };
  const drawn = () => alive(source).slice(5).map(({ id }) => id).length;
  await press('many');
  line.live.close({ code: 'E_NETWORK', message: 'gone' });
  await screen.settle();
  await press('last');
  await press('undo');
  await press('retry');
  assert.deepEqual([drawn(), screen.getByTestId('redo-state').text], [40, 'true']);
  await press('undo');
  assert.equal(drawn(), 39);
  await press('redo');
  assert.deepEqual([drawn(), alive(source).at(-1).id], [40, 'many-39']);
  await press('redo');
  assert.deepEqual([alive(source).at(-1).id, screen.getByTestId('redo-state').text], ['last', 'false']);
});

test('what is changed there and back without Logic is no step, and nothing is sent of it', async () => {
  const { screen, line, source } = await twoDrawings(`const live = useDrawing(actions.syncDrawing, 'a', 'editor');
  const first = live.now()?.elements[0];
  const move = (by: number, step: string) => live.commit([{ op: 'update', id: first!.id, set: { x: live.now()!.elements[0].x + by } }], step);
  return <page>
    <button aria-label="Right" data-testid="right" onClick={() => move(0.1, 'held')} />
    <button aria-label="Left" data-testid="left" onClick={() => move(-0.1, 'held')} />
    <button aria-label="Other" data-testid="other" onClick={() => move(50, 'other')} />
    <button aria-label="Undo" data-testid="undo" onClick={() => live.say({ t: 'undo' })} />
    <button aria-label="Retry" data-testid="retry" onClick={() => void live.retry()} />
    <text data-testid="stand">{[first?.x, live.state?.canUndo, live.hasUnsent].join()}</text>
  </page>;`);
  const press = async id => {
    screen.press(screen.getByTestId(id));
    await screen.settle();
    return screen.getByTestId('stand').text;
  };
  const { x } = source.getState().drawing.elements[0];
  line.live.close({ code: 'E_NETWORK', message: 'gone' });
  await screen.settle();
  await press('right');
  assert.equal(await press('left'), `${x},false,false`);
  await press('other');
  await press('right');
  assert.equal(await press('left'), `${x + 50},true,true`);
  assert.equal(await press('undo'), `${x},false,false`, 'one undo takes back what is seen');
  await press('retry');
  assert.deepEqual([source.getState().drawing.elements[0].x, source.getState().canUndo], [x, false]);
});

for (const [when, way] of Object.entries({
  'each answered at once': {},
  'while the answers are late': { isSlow: true },
  'over a connection lost before the first answer': { isSlow: true, isCut: true },
}))
  test(`the page shows what Logic has after steps there and back that rounding does not bring to where they began, ${when}`, async () => {
    const { screen, line, catchUp, source } = await twoDrawings(`const live = useDrawing(actions.syncDrawing, 'a', 'editor');
  // On nothing and with nothing on it: then Logic has no other reason to send more than it was told.
  const box = live.now()?.elements.find(({ id }) => id === 'box');
  const move = (x: number, step: string) => live.commit([{ op: 'update', id: 'box', set: { x } }], step);
  const by = (dx: number) => move(box!.x + dx, 'held');
  return <page>
    <button aria-label="Start" data-testid="start" onClick={() => live.commit([{ op: 'add', elements: [{ ...live.now()!.elements[0], id: 'box', boundElements: null, x: 90 }] }], 'start')} />
    <button aria-label="Far" data-testid="far" onClick={() => move(15.274, 'drag')} />
    <button aria-label="Right" data-testid="right" onClick={() => by(1)} />
    <button aria-label="Left" data-testid="left" onClick={() => by(-1)} />
    <button aria-label="Undo" data-testid="undo" onClick={() => live.say({ t: 'undo' })} />
    <button aria-label="Retry" data-testid="retry" onClick={() => void live.retry()} />
    <text data-testid="x">{box?.x}</text>
  </page>;`);
    const press = async (...ids) => {
      for (const id of ids) {
        screen.press(screen.getByTestId(id));
        await screen.settle();
      }
    };
    const both = () => [Number(screen.getByTestId('x').text), byId(source.getState().drawing, 'box').x];
    await press('start', 'far');
    line.isSlow = Boolean(way.isSlow);
    await press('right', 'right', 'right', 'left', 'left', 'left');
    if (way.isCut) {
      line.live.close({ code: 'E_NETWORK', message: 'gone' });
      line.held.length = 0;
      line.isSlow = false;
      await screen.settle();
      await press('retry');
    }
    await catchUp();
    assert.deepEqual(both(), [15.274, 15.274]);
    await press('undo');
    assert.deepEqual(both(), [90, 90]);
  });

test('one redo brings back what was taken back without Logic, though an undo since found nothing or was brought back elsewhere', async () => {
  const { screen, line, source } = await twoDrawings(hands);
  const press = async id => {
    screen.press(screen.getByTestId(id));
    await screen.settle();
  };
  line.live.close({ code: 'E_NETWORK', message: 'gone' });
  await screen.settle();
  for (const id of ['last', 'undo', 'retry', 'undo', 'redo']) await press(id);
  assert.equal(alive(source).at(-1).id, 'last');

  line.live.close({ code: 'E_NETWORK', message: 'gone' });
  await screen.settle();
  for (const id of ['many', 'undo', 'retry']) await press(id);
  source.undo();
  source.redo();
  await screen.settle();
  await press('redo');
  assert.equal(alive(source).at(-1).id, 'many-39');
});

test('a clip with a photo larger than a message goes in', async () => {
  const { screen, source } = await twoDrawings(editors);
  layBoard(screen, 'board', at.width, at.height);
  const dataURL = `data:image/jpeg;base64,/9j/${'A'.repeat(200_000)}`;
  const elements = [shape('one', 'rectangle', 0, 200, 40, 40), { ...shape('pic', 'rectangle', 0, 0, 100, 80), type: 'image', fileId: 'f1', status: 'saved', scale: [1, 1], crop: null }];
  keysOf(screen).paste({ text: JSON.stringify({ type: 'excalidraw/clipboard', elements, files: { f1: { id: 'f1', mimeType: 'image/jpeg', dataURL, created: 1 } } }), files: [] });
  await screen.settle();
  assert.equal(alive(source).length, 7);
  assert.equal(source.getState().drawing.files.f1.dataURL, dataURL);
});

test('an id that is no key is given one', () => {
  for (const id of ['画'.repeat(200), 'x'.repeat(500), 'a\u0000b', 'with space']) assert.match(keyOf(id), /^[\x21-\x7e]{1,100}$/);
  assert.equal(keyOf('login'), 'login');
});

test('from where Fit leaves a drawing, a pan of a screen either way keeps the zero of its layers', () => {
  // Another zero places every tile and every name anew.
  const camera = fitted({ x: -40, y: 10, width: 10_400, height: 5_000 }, { width: 414, height: 814 });
  const zero = ({ at }) => at.join();
  for (const [dx, dy] of [[-400, 0], [400, 0], [0, -800], [0, 800], [-30, -30]]) assert.equal(zero(layerOrigin(panned(camera, dx, dy))), zero(layerOrigin(camera)), `${dx}, ${dy}`);
});
