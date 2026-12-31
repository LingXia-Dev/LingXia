import { test } from 'node:test';
import assert from 'node:assert/strict';
import { drawn, layBoard, renderExample, renderPage, zh } from '../testing/harness.mjs';
import { createHuapingSource } from '../source/source.ts';
import { createHuapingSources } from '../source/sources.ts';
import { serializeDrawing } from '../schema/parse.ts';
import { flow, shape } from '../testing/make.mjs';
import { addOps } from '../edit/edit.ts';
import { roughMeter } from '../geometry/text.ts';

const named = (screen, label) => screen.queryAll(node => node.props.ariaLabel === label);
const texts = drawings => drawings.flatMap(({ texts: words }) => words);
const surface = screen => screen.queryAll(node => node.props.ariaLabel === 'Signing in')[0];
const at = { width: 800, height: 600 };

test('the whole drawing is drawn, fitted to its box, once the box has a size', async () => {
  const screen = await renderExample('HuapingView/HuapingView', 'Whiteboard');
  assert.equal(screen.queryAll(node => node.tag === 'canvas').length, 0);
  const pictures = layBoard(screen, 'board');
  assert.ok(pictures.length >= 1);
  for (const word of ['Signing in', 'Person', 'Sign-in form', 'Known?', 'Session']) assert.ok(texts(pictures).includes(word), word);
});

test('a drag pans without drawing anything again; a pinch draws again when it ends', async () => {
  const screen = await renderExample('HuapingView/HuapingView', 'Whiteboard');
  layBoard(screen, 'board');
  screen.pointer(surface(screen), { phase: 'down', x: 400, y: 300, ...at });
  screen.pointer(surface(screen), { phase: 'move', x: 420, y: 310, ...at });
  screen.pointer(surface(screen), { phase: 'up', x: 420, y: 310, ...at });
  assert.equal(drawn(screen).filter(({ ops }) => ops.length).length, 0, 'a short pan only moves the sheet');

  screen.pinch(surface(screen), { phase: 'start', x: 400, y: 300, ...at });
  screen.pinch(surface(screen), { phase: 'move', x: 400, y: 300, scale: 1.3, ...at });
  assert.equal(drawn(screen).filter(({ ops }) => ops.length).length, 0, 'stretched while the fingers move');
  screen.pinch(surface(screen), { phase: 'end', x: 400, y: 300, ...at });
  assert.ok(drawn(screen).some(({ ops }) => ops.length), 'drawn sharp once they lift');
});

test('pressing a linked element opens its link; dragging over it does not', async () => {
  const screen = await renderExample('HuapingView/HuapingView', 'Whiteboard');
  layBoard(screen, 'board');
  const link = named(screen, 'Open link: Rectangle: Session')[0];
  assert.ok(link, 'the linked shape is a button');
  const { insetLeft: left, insetTop: top, width, height } = link.props;
  const holder = link.parent.props.transform.translate;
  const [x, y] = [left + width / 2 + holder[0], top + height / 2 + holder[1]];
  screen.pointer(surface(screen), { phase: 'down', x, y, ...at });
  screen.pointer(surface(screen), { phase: 'move', x: x + 40, y, ...at });
  screen.pointer(surface(screen), { phase: 'up', x: x + 40, y, taps: 0, ...at });
  assert.ok(screen.getByText('Session is linked: press it.'));
  screen.pointer(surface(screen), { phase: 'down', x: x + 40, y, ...at });
  screen.pointer(surface(screen), { phase: 'up', x: x + 40, y, taps: 1, ...at });
  assert.ok(screen.getByText('Would open https://example.com/session from session'));
  const accessible = await renderExample('HuapingView/HuapingView', 'Whiteboard');
  layBoard(accessible, 'board');
  accessible.press(named(accessible, 'Open link: Rectangle: Session')[0]);
  assert.ok(accessible.getByText('Would open https://example.com/session from session'));
});

test('zoom buttons step and fit goes back to the whole drawing', async () => {
  const screen = await renderExample('HuapingView/HuapingView', 'Whiteboard');
  layBoard(screen, 'board', 900, 700);
  const level = () => screen.queryAll(node => /^\d+%$/.test(node.text ?? ''))[0].text;
  const first = level();
  screen.press(named(screen, 'Zoom in')[0]);
  assert.notEqual(level(), first);
  screen.press(named(screen, 'Fit to screen')[0]);
  assert.equal(level(), first);
});

test('elements are named in the page language, words included', async () => {
  const screen = await renderExample('HuapingView/HuapingView', 'InText', zh);
  layBoard(screen, 'board-in-text');
  assert.equal(named(screen, '矩形：Search').length, 1);
  assert.equal(named(screen, '画框：Home').length, 1);
});

test('an empty drawing says so and has no zoom buttons', async () => {
  const screen = await renderExample('HuapingView/HuapingView', 'Empty');
  layBoard(screen, 'empty-board');
  assert.ok(screen.getByText('Nothing drawn yet'));
  assert.equal(named(screen, 'Zoom in').length, 0);
});

const live = linked => `import { useView } from '@lingxia/view';
import { HuapingView } from ${JSON.stringify(`${linked}/src/HuapingView/HuapingView`)};
export function render() {
  const { actions } = useView();
  return <page><HuapingView channel={actions.syncDrawing} drawingKey="flow" label="Flow" data-testid="board" className="h-80"
    recoveryActions={<button data-testid="recover"><text>Open again</text></button>} /></page>;
}
`;

test('a live drawing shows once it is loaded and follows what changes in Logic', async () => {
  const source = createHuapingSource({ key: 'flow' });
  await source.open();
  source.apply([{ op: 'add', elements: flow().elements }]);
  const screen = await renderPage(live, { channels: { syncDrawing: (params, channel) => source.serve(params, channel) } });
  await screen.settle();
  layBoard(screen, 'board');
  assert.equal(named(screen, 'Rectangle: Login').length, 1);
  source.apply(addOps(source.getState().drawing, [shape('added', 'ellipse', 100, 200, 90, 60)], roughMeter));
  await screen.settle();
  assert.equal(named(screen, 'Ellipse').length, 1);
  source.close();
});

for (const [part, load, title, explanation] of [
  ['HuapingEditor', async () => ({ missing: 'access-revoked' }), "Can't access this file", 'The app no longer has access to it.'],
  ['HuapingView', async () => { throw Object.assign(new Error(), { code: 'E_NOT_FOUND', reason: 'handleForgotten' }); }, "Can't access this file", 'The app no longer has access to it.'],
  ['HuapingView', async () => ({ missing: 'not-found' }), 'File not found', 'It was moved or deleted.'],
  ['HuapingEditor', async () => null, 'File not found', 'It was moved or deleted.'],
]) test(`${part} shows “${title}” and the app's action`, async () => {
  const drawings = createHuapingSources(() => ({ load }));
  const screen = await renderPage(linked => `import { useLocal, useView } from '@lingxia/view';
import { ${part} } from ${JSON.stringify(`${linked}/src/${part}/${part}`)};
export function render() {
  const { actions } = useView();
  const picked = useLocal(false);
  return <page><${part} channel={actions.sync} drawingKey="file" className="grow"
    recoveryActions={<button data-testid="recover" onClick={() => picked.set(true)}><text>Open again</text></button>} />
    {picked.value && <text>Picker</text>}</page>;
}`, { channels: { sync: drawings.serve } });
  await screen.settle();
  assert.ok(screen.getByText(title));
  assert.ok(screen.getByText(explanation));
  screen.press(screen.getByTestId('recover'));
  assert.ok(screen.getByText('Picker'));
});

test('when access is lost while reading, the drawing stays beside the recovery action', async () => {
  let revoked = false;
  const drawings = createHuapingSources(() => ({ load: async () => revoked ? { missing: 'access-revoked' } : { drawing: flow(), version: '1' } }));
  const source = await drawings.open('flow');
  const screen = await renderPage(live, { channels: { syncDrawing: drawings.serve } });
  await screen.settle();
  layBoard(screen, 'board');
  revoked = true;
  await source.refresh();
  await screen.settle();
  assert.equal(named(screen, 'Rectangle: Login').length, 1);
  assert.ok(screen.getByTestId('recover'));
  assert.ok(screen.getByText("Can't access this file The app no longer has access to it."));
  revoked = false;
  await source.refresh();
  await screen.settle();
  assert.equal(screen.queryAll(node => node.testId === 'recover').length, 0);
});

test('a drawing that cannot be opened offers to try again', async () => {
  let opens = 0;
  const source = createHuapingSource({ key: 'flow' });
  await source.open();
  const screen = await renderPage(live, {
    channels: {
      syncDrawing(params, channel) {
        opens++;
        if (opens === 1) channel.close({ code: 'E_NETWORK', message: 'offline' });
        else source.serve(params, channel);
      },
    },
  });
  await screen.settle();
  assert.ok(screen.getByText('The drawing could not be opened'));
  let button = screen.getByText('Try again');
  while (button.tag !== 'button') button = button.parent;
  screen.press(button);
  await screen.settle();
  assert.equal(opens, 2);
  source.close();
});


/** A page that switches between two drawings of its sources, or none, with buttons that use a handle. */
const switching = linked => `import { useLocal, useView } from '@lingxia/view';
import { HuapingView, useHuapingNav } from ${JSON.stringify(`${linked}/src/HuapingView/HuapingView`)};
export function render() {
  const { actions } = useView();
  const nav = useHuapingNav(), key = useLocal('');
  const said = useLocal('');
  const picture = () => { nav.toImage().then(said.set, error => said.set(error.message)); };
  return <page>
    <text data-testid="state">{nav.state.tool + ' ' + Math.round(nav.state.zoom * 100)}</text>
    <text data-testid="said">{said.value}</text>
    <button data-testid="flow" onClick={() => { key.set('flow'); nav.show('login'); }}><text>Flow</text></button>
    <button data-testid="other" onClick={() => { key.set('other'); nav.fit(); nav.show('far'); }}><text>Other</text></button>
    <button data-testid="none" onClick={() => { key.set(''); picture(); }}><text>None</text></button>
    <button data-testid="show" onClick={() => nav.show('far')}><text>Show</text></button>
    <button data-testid="box" onClick={() => { nav.show({ x: 5000, y: 0, width: 400, height: 60 }); nav.setZoom(2); }}><text>Box</text></button>
    <button data-testid="closest" onClick={() => nav.setZoom(99)}><text>Closest</text></button>
    <button data-testid="wrong" onClick={() => { try { nav.show({ x: 1, y: 1 }); } catch (error) { said.set(error.message); } }}><text>Wrong</text></button>
    <button data-testid="undo" onClick={() => nav.undo()}><text>Undo</text></button>
    {key.value !== '' && <HuapingView channel={actions.syncDrawing} drawingKey={key.value} nav={nav} data-testid="board" className="h-80" />}
  </page>;
}
`;

test('a page is told the zoom of a drawing that is fitted again as it grows', async () => {
  const screen = await renderPage(
    linked => `import { useLocal } from '@lingxia/view';
import { sketch } from ${JSON.stringify(`${linked}/src/schema/index`)};
import { HuapingView, useHuapingNav } from ${JSON.stringify(`${linked}/src/HuapingView/HuapingView`)};
const upTo = x => sketch().shape('near', 'rectangle', [0, 0, 100, 60]).shape('far', 'rectangle', [x, 0, 100, 60]).drawing();
const [small, large] = [upTo(1000), upTo(4000)];
export function render() {
  const nav = useHuapingNav(), isLarge = useLocal(false);
  return <page><text data-testid="zoom">{String(nav.state.zoom)}</text><button data-testid="grow" onClick={() => isLarge.set(true)}><text>Grow</text></button><HuapingView drawing={isLarge.value ? large : small} nav={nav} data-testid="board" className="h-80" /></page>;
}
`,
  );
  await screen.settle();
  layBoard(screen, 'board', 360, 320);
  await screen.settle();
  const zoom = () => Number(screen.getByTestId('zoom').text);
  const before = zoom();
  screen.press(screen.getByTestId('grow'));
  await screen.settle();
  assert.ok(zoom() < before / 2, `${before} to ${zoom()}`);
});

/** Runs `act` and tells what was written to the log for the app's developer meanwhile. */
async function logged(act) {
  const lines = [];
  const { error } = console;
  console.error = (...words) => { lines.push(words.map(String).join(' ')); };
  try { await act(); } finally { console.error = error; }
  return lines;
}

test('a handle drives the board its handler leaves on the page, and says so when there is none', async () => {
  const drawings = { flow: flow(), other: { ...flow(), elements: [shape('near', 'rectangle', 0, 0, 100, 60), shape('far', 'ellipse', 5000, 0, 100, 60)] } };
  const sources = createHuapingSources(key => ({ load: async () => ({ text: serializeDrawing(drawings[key]), version: '1' }) }));
  const screen = await renderPage(switching, { channels: { syncDrawing: sources.serve } });
  const state = () => screen.getByTestId('state').text;
  const press = async id => { screen.press(screen.getByTestId(id)); await screen.settle(); };
  /** Where the ellipse is seen across the board: its button for a screen reader stands over it. */
  const seenAt = () => {
    const { props, parent } = named(screen, 'Ellipse')[0];
    return Math.round(props.insetLeft + props.width / 2 + parent.props.transform.translate[0]);
  };

  const [line, ...more] = await logged(() => press('undo'));
  assert.match(line, /nav\.undo failed .*on no board/);
  assert.equal(more.length, 0);

  await press('flow');
  layBoard(screen, 'board');
  await screen.settle();
  assert.equal(state(), 'hand 100', 'one shape, at up to its own size');

  await press('other');
  assert.equal(state(), 'select 100', 'nothing is told of a board that is gone');
  layBoard(screen, 'board');
  await screen.settle();
  assert.equal(state(), 'hand 100');
  assert.equal(seenAt(), 400, 'what was asked with the switch is done on the drawing it went to');
  assert.match((await logged(() => press('undo')))[0], /only a HuapingEditor has `undo`/);

  await press('box');
  assert.equal(state(), 'hand 200');
  assert.equal(seenAt(), 100, 'the middle of the box is in the middle, at the zoom asked for with it');
  await press('closest');
  assert.equal(state(), 'hand 1000', 'as near as the board goes');
  await press('wrong');
  assert.match(screen.getByTestId('said').text, /ids, or a box \{ x, y, width, height \}/);

  assert.deepEqual(await logged(() => press('none')), []);
  assert.match(screen.getByTestId('said').text, /on no board/);
  sources.close?.();
});

test('pictures asked for while one is made are made after it, each of the drawing as it was asked for', async () => {
  const screen = await renderPage(
    linked => `import { useLocal } from '@lingxia/view';
import { sketch } from ${JSON.stringify(`${linked}/src/schema/index`)};
import { HuapingView, useHuapingNav } from ${JSON.stringify(`${linked}/src/HuapingView/HuapingView`)};
const plan = sketch().shape('small', 'rectangle', [0, 0, 100, 60]).shape('wide', 'rectangle', [0, 200, 400, 60]);
export function render() {
  const nav = useHuapingNav(), said = useLocal(''), drawing = useLocal(plan.drawing());
  const picture = ids => { nav.toImage(ids === undefined ? undefined : { ids }).then(path => said.set(said.value + ' ' + path), error => said.set(said.value + ' ' + error.message)); };
  return <page>
    <text data-testid="said">{said.value}</text>
    <button data-testid="two" onClick={() => { picture('small'); picture('nobody'); picture('wide'); }}><text>Two</text></button>
    <button data-testid="all" onClick={() => picture()}><text>All</text></button>
    <button data-testid="clear" onClick={() => drawing.set({ ...plan.drawing(), elements: [] })}><text>Clear</text></button>
    <HuapingView drawing={drawing.value} nav={nav} data-testid="board" className="h-80" />
  </page>;
}
`,
  );
  const press = async id => { screen.press(screen.getByTestId(id)); await screen.settle(); };
  const asked = [];
  screen.host.__lingxiaCanvasToImage = (...args) => { asked.push(args); return true; };
  /** The device lays out the picture on the page, is asked for its file and answers. */
  const made = async path => {
    const [canvas, ...more] = screen.queryAll(node => node.tag === 'canvas' && node.props.opacity === 0);
    assert.equal(more.length, 0);
    const { width, height } = canvas.props;
    screen.layout(canvas, { width, height });
    screen.host.__lingxiaTakeCanvas();
    return { width: Math.round(width), done: async () => { screen.host.__lingxiaCanvasPicture(asked.at(-1)[0], path, null); await screen.settle(); } };
  };
  layBoard(screen, 'board');
  await press('two');
  const small = await made('small.png');
  await press('all');
  await press('clear');
  assert.equal(asked.length, 1, 'one asked for later does not start the first again');
  await small.done();
  const wide = await made('wide.png');
  await wide.done();
  const all = await made('all.png');
  await all.done();
  assert.ok(small.width < 200 && wide.width > 400 && all.width === wide.width);
  assert.equal(asked.length, 3);
  assert.match(screen.getByTestId('said').text, /nothing to make a picture of.* small\.png wide\.png all\.png$/);
  assert.equal(screen.queryAll(node => node.tag === 'canvas' && node.props.opacity === 0).length, 0);
});

test('a value that is no drawing, and a board without a height, are named to the developer', async () => {
  const page = props => linked => `import { HuapingView } from ${JSON.stringify(`${linked}/src/HuapingView/HuapingView`)};
export function render() { return <page><HuapingView ${props} data-testid="board" /></page>; }
`;
  assert.match((await logged(() => renderPage(page('drawing="<html>"'))))[0], /`drawing` holds no drawing/);
  const screen = await renderPage(page('drawing={{ type: "excalidraw", elements: [] }}'));
  const lines = await logged(() => { layBoard(screen, 'board', 800, 0); layBoard(screen, 'board', 700, 0); });
  assert.equal(lines.length, 1);
  assert.match(lines[0], /HuapingView has no height .*`grow`/);
});

test('a view and an editor open at an element, once, and again when the page names another', async () => {
  const far = [shape('here', 'rectangle', 0, 0, 200, 100), shape('there', 'rectangle', 9000, 7000, 200, 100)];
  const source = createHuapingSource({ key: 'flow', load: async () => ({ text: JSON.stringify({ type: 'excalidraw', version: 2, elements: far }), version: '1' }) });
  await source.open();
  for (const name of ['HuapingView', 'HuapingEditor']) {
    const screen = await renderPage(
      linked => `import { useLocal, useView } from '@lingxia/view';
import { ${name} } from ${JSON.stringify(`${linked}/src/${name}/${name}`)};
export function render() {
  const { actions } = useView();
  const at = useLocal('there');
  const others = useLocal(0);
  return <page><button data-testid="other" onClick={() => at.set("here")}>Other</button><button data-testid="again" onClick={() => others.set(others.value + 1)}>{String(others.value)}</button><${name} channel={actions.syncDrawing} drawingKey="flow" openAt={at.value} label="Signing in" data-testid="board" className="grow" /></page>;
}
`,
      { env: { sizeClass: 'regular', pointer: 'fine', viewport: at }, channels: { syncDrawing: (params, channel) => source.serve(params, channel) } },
    );
    await screen.settle();
    layBoard(screen, 'board', at.width, at.height);
    await screen.settle();
    const isThere = id => screen.queryAll(node => node.testId === `board-${id}`).length > 0;
    const marks = () => screen.queryAll(({ tag, children, props }) => tag === 'view' && children.length === 0 && props.onLayout && props.ariaHidden);
    const laid = () => { for (let i = 0; i < marks().length; i++) screen.layout(marks()[i], { width: 0, height: 0 }); };
    assert.deepEqual([isThere('there'), isThere('here')], [true, false], `${name}: the first thing drawn is what it opens at`);
    laid();
    await screen.settle();
    assert.deepEqual([isThere('there'), isThere('here')], [true, false], name);
    screen.press(named(screen, 'Fit to screen')[0]);
    await screen.settle();
    screen.press(screen.getByTestId('again'));
    laid();
    await screen.settle();
    assert.ok(isThere('there') && isThere('here'), `${name}: the person moved on, and is not pulled back`);
    screen.press(screen.getByTestId('other'));
    await screen.settle();
    laid();
    await screen.settle();
    assert.deepEqual([isThere('there'), isThere('here')], [false, true], name);
  }
  source.close();
});

test('a live thumbnail takes the source name unless the page names it', async () => {
  const source = createHuapingSource({ key: 'flow', label: 'Source title' });
  await source.open();
  const screen = await renderPage(linked => `import { useView } from '@lingxia/view';
import { HuapingView } from ${JSON.stringify(linked + '/src/HuapingView/HuapingView')};
export function render() {
  const { actions } = useView();
  return <page>
    <HuapingView channel={actions.sync} drawingKey="flow" onClick={() => {}} className="h-80" data-testid="automatic" />
    <HuapingView channel={actions.sync} drawingKey="flow" label="Page title" onClick={() => {}} className="h-80" data-testid="named" />
  </page>;
}`, { channels: { sync: (params, channel) => source.serve(params, channel) } });
  await screen.settle();
  assert.equal(screen.getByTestId('automatic').props.ariaLabel, 'Source title');
  assert.equal(screen.getByTestId('named').props.ariaLabel, 'Page title');
  source.close();
});

test('a fixed reader also explains a refused tool and keeps the hand', async () => {
  const screen = await renderPage(linked => `import { HuapingView, useHuapingNav } from ${JSON.stringify(linked + '/src/HuapingView/HuapingView')};
export function render() {
  const nav = useHuapingNav();
  return <page>
    <button data-testid="draw" onClick={() => nav.setTool('pen')}><text>Draw</text></button>
    <text data-testid="mode">{String(nav.state.readOnly) + ' ' + nav.state.tool}</text>
    <HuapingView drawing={${JSON.stringify(flow())} as any} nav={nav} className="h-80" data-testid="board" />
  </page>;
}`);
  layBoard(screen, 'board');
  screen.press(screen.getByTestId('draw'));
  await screen.settle();
  assert.equal(screen.getByTestId('mode').text, 'true hand');
  assert.ok(screen.getByText('This drawing can only be read'));
});
