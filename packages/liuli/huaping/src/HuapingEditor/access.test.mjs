import assert from 'node:assert/strict';
import { test } from 'node:test';
import { alive, broad, drag, fileOf, fromMenu, middleOf, named, one, open, press, seeded, surface, tap, wide } from '../testing/board.mjs';
import { layBoard, renderPage } from '../testing/harness.mjs';
import { shape } from '../testing/make.mjs';
import { doc } from './HuapingEditor.doc.ts';

const click = async (screen, id) => {
  screen.press(screen.getByTestId(id));
  await screen.settle();
};
const blank = () => seeded({ load: async () => ({ text: '', version: '1' }) });
const touch = { ...broad, pointer: 'coarse' };

test('the placement button takes no touch area and adds one thing with its words open', async () => {
  const source = await blank();
  const screen = await open(source, touch, {}, 'hasStylePanel={false}');
  for (const [tool, what] of [['rectangle', 'a rectangle'], ['ellipse', 'an ellipse'], ['diamond', 'a diamond'], ['stickynote', 'a note'], ['frame', 'a frame'], ['text', 'text']]) {
    await click(screen, 'board-tool-' + tool);
    const button = one(screen, 'Add ' + what + ' here');
    assert.deepEqual([button.tag, button.props.position, button.props.pointerEvents, button.props.width, button.props.height], ['button', 'absolute', 'none', 1, 1]);
    assert.ok(!button.props.ariaHidden);
    screen.press(button);
    await screen.settle();
    assert.ok(screen.getByTestId('board-text'));
    if (tool === 'text') screen.type(screen.getByTestId('board-text'), 'Typed');
    await click(screen, 'board-done');
    assert.equal(alive(source).at(-1).type, tool);
    if (tool === 'rectangle') assert.deepEqual(middleOf(screen, alive(source)[0].id).map(Math.round), [640, 350]);
    assert.equal(named(screen, 'Add ' + what + ' here').length, 0);
  }
  await click(screen, 'board-tool-pen');
  assert.ok(!screen.queryAll(node => /^Add .* here$/.test(node.props.ariaLabel)).length);
  source.close();
});

test('Pick several and Connect bind the arrow in pick order, skip existing connections and undo together', async () => {
  const source = await seeded();
  source.apply([{ op: 'delete', ids: ['arrow'] }]);
  const screen = await open(source, touch, {}, 'defaultStyle={{ elbowed: true, strokeColor: "#1971c2" }}');
  const pair = async (first, second) => {
    await click(screen, 'board-' + first);
    await click(screen, 'board-selection-several');
    await click(screen, 'board-' + second);
    await click(screen, 'board-selection-more');
  };
  await pair('session', 'login');
  press(screen, 'Connect');
  await screen.settle();
  const arrow = alive(source).find(each => each.type === 'arrow');
  assert.deepEqual([arrow.startBinding.elementId, arrow.endBinding.elementId, arrow.elbowed, arrow.strokeColor], ['session', 'login', true, '#1971c2']);
  assert.ok(one(screen, 'Arrow from Session to Login'));
  // Picking several is over: the next press picks one thing.
  await click(screen, 'board-login');
  assert.ok(!screen.queryAll(node => node.tag === 'button' && node.props.role === 'option' && node.props.ariaSelected && node !== screen.getByTestId('board-login')).length);
  await pair('login', 'session');
  assert.ok(!screen.queryAll(node => node.text === 'Connect').length);
  source.undo();
  await screen.settle();
  assert.deepEqual(alive(source).filter(each => each.type === 'arrow'), []);
  source.close();
});

test('every button on the bars takes a press and no bar is empty, at every width, editing or only read', async () => {
  // As the engine has it: what does not say takes it from what it is in.
  const isPressable = node => {
    for (let each = node; each; each = each.parent) if (each.props?.pointerEvents) return each.props.pointerEvents !== 'none';
    return true;
  };
  const isEmpty = node => node.tag !== 'button' && node.tag !== 'text' && (node.children ?? []).every(isEmpty);
  for (const saveMode of ['auto', 'manual']) {
    const source = await seeded({ save: async () => ({ version: '2' }), saveMode });
    for (const width of [390, 760, 1000, 1280]) {
      for (const props of ['', 'readOnly']) {
        const at = `${width} ${saveMode} ${props}`;
        const screen = await open(source, { ...wide, sizeClass: width < 600 ? 'compact' : 'regular', viewport: { width, height: 700 } }, {}, props);
        if (!props) await click(screen, 'board-login');
        // What is drawn has a button for a screen reader only: a hand presses the board.
        const dead = screen.queryAll(node => node.tag === 'button' && node.props.role !== 'option' && !isPressable(node)).map(node => node.props.ariaLabel);
        assert.deepEqual(dead, [], at);
        assert.ok(one(screen, 'Fit to screen'));
        assert.deepEqual([named(screen, 'Undo').length, named(screen, 'Save').length], props ? [0, 0] : [1, saveMode === 'manual' ? 1 : 0], at);
        assert.equal(screen.queryAll(node => node.props.boxShadow && node.props.pointerEvents === 'auto' && isEmpty(node)).length, 0, `${at}: a bar with nothing on it`);
      }
    }
    source.close();
  }
});

const withNav = (part, props = '') => linked => `import { useView, useLocal } from '@lingxia/view';
import { ${part}, useHuapingNav } from ${JSON.stringify(linked + '/src/' + part + '/' + part)};
export function render() {
  const { actions } = useView();
  const nav = useHuapingNav();
  const read = useLocal(true);
  const ran = useLocal(false);
  return <page>
    <text data-testid="state">{JSON.stringify([nav.state.readOnly, nav.state.tool, nav.state.selectedIds, nav.state.style.strokeColor, ran.value])}</text>
    <button data-testid="toggle" onClick={() => read.set(!read.value)}><text>Toggle</text></button>
    <button data-testid="edit" onClick={() => nav.edit(plan => { ran.set(true); plan.move('login', 20, 0); })}><text>Edit</text></button>
    <button data-testid="select" onClick={() => nav.select('login')}><text>Pick</text></button>
    <button data-testid="style" onClick={() => nav.setStyle({ strokeColor: '#ff0000' })}><text>Style</text></button>
    <button data-testid="tool" onClick={() => nav.setTool('ellipse')}><text>Tool</text></button>
    {(['laser', 'hand'] as const).map(tool => <button key={tool} data-testid={tool} onClick={() => nav.setTool(tool)}><text>{tool}</text></button>)}
    <button data-testid="picture" onClick={() => nav.pickImage()}><text>Picture</text></button>
    <${part} channel={actions.sync} drawingKey="flow" nav={nav} className="grow" data-testid="board" ${props} />
  </page>;
}`;

const page = async (source, part, props) => {
  const screen = await renderPage(withNav(part, props), { env: broad, channels: { sync: (params, channel) => source.serve(params, channel) } });
  await screen.settle();
  layBoard(screen, 'board', 1280, 700);
  await screen.settle();
  return screen;
};

test('a page takes the laser on a board that only shows, also without a toolbar, and puts it away', async () => {
  const source = await seeded();
  const screen = await page(source, 'HuapingEditor', 'readOnly hasToolbar={false}');
  const tool = () => JSON.parse(screen.getByTestId('state').text)[1];
  const moved = async () => {
    const [x] = middleOf(screen, 'login');
    drag(screen, [600, 600], [700, 600]);
    await screen.settle();
    return Math.round(middleOf(screen, 'login')[0] - x);
  };
  for (const [next, by] of [['laser', 0], ['hand', 100]]) {
    screen.press(screen.getByTestId(next));
    await screen.settle();
    assert.equal(tool(), next);
    assert.equal(await moved(), by);
  }
  source.close();
});

for (const part of ['HuapingView', 'HuapingEditor']) test(part + ' tells the page and the person when the drawing can only be read', async () => {
  let picked = 0;
  const source = await seeded({ label: 'Board title', pickImage: async () => { picked++; return null; } });
  const screen = await page(source, part, part === 'HuapingEditor' ? 'readOnly={read.value} defaultTool="rectangle" tools={["rectangle"]}' : '');
  assert.ok(one(screen, 'Board title'));
  const state = () => JSON.parse(screen.getByTestId('state').text);
  const before = state();
  assert.deepEqual(before.slice(0, 3), [true, 'hand', []]);
  const drawing = source.getState().drawing;
  await click(screen, 'select');
  assert.deepEqual(state(), before);
  assert.equal(screen.queryAll(node => node.text === 'This drawing can only be read').length, 0);
  for (const id of ['edit', 'style', 'tool', 'picture']) {
    await click(screen, id);
    assert.ok(screen.getByText('This drawing can only be read'));
    assert.deepEqual(state(), before);
    assert.equal(source.getState().drawing, drawing);
    if (part === 'HuapingEditor') screen.press(one(screen, 'Dismiss'));
    else press(screen, 'Dismiss');
    await screen.settle();
    assert.equal(screen.queryAll(node => node.text === 'This drawing can only be read').length, 0);
  }
  assert.equal(picked, 0);
  if (part === 'HuapingEditor') {
    await click(screen, 'toggle');
    assert.deepEqual(state().slice(0, 2), [false, 'rectangle']);
    await click(screen, 'toggle');
    assert.deepEqual(state(), before);
  }
  source.close();
});

test('a source marked read-only gives the hand even when the page asks for a drawing tool', async () => {
  const source = await seeded({ load: async () => ({ text: '', version: '1', readOnly: true }) });
  const screen = await page(source, 'HuapingEditor', 'defaultTool="ellipse"');
  assert.deepEqual(JSON.parse(screen.getByTestId('state').text).slice(0, 2), [true, 'hand']);
  await click(screen, 'edit');
  assert.ok(screen.getByText('This drawing can only be read'));
  source.close();
});

test('the board and its saved picture use the source name unless the page supplies one', async () => {
  const kept = globalThis.lx;
  const names = [];
  globalThis.lx = { ...kept, pick: { saveFile: async options => { names.push(options.suggestedName); return { status: 'ok' }; } } };
  try {
    for (const label of [undefined, 'Page title']) {
      const source = await seeded({ label: 'Source title' });
      const screen = await page(source, 'HuapingEditor', label ? 'label="Page title"' : '');
      const title = label ?? 'Source title';
      assert.equal(surface(screen).props.ariaLabel, title);
      let token;
      screen.host.__lingxiaCanvasToImage = given => { token = given; return true; };
      await fromMenu(screen, [400, 600], 'savePicture');
      await click(screen, 'board-export-save');
      const [canvas] = screen.queryAll(node => node.tag === 'canvas' && node.props.opacity === 0);
      screen.layout(canvas, { width: canvas.props.width, height: canvas.props.height });
      screen.host.__lingxiaTakeCanvas();
      screen.host.__lingxiaCanvasPicture(token, 'lx://usercache/board.png');
      await screen.settle();
      assert.equal(names.at(-1), title + '.png');
      source.close();
    }
  } finally {
    globalThis.lx = kept;
  }
});

test('the published keyboard table explains drawing order, placement and the unavailable sideways jump', () => {
  const rows = doc.accessibility.keyboard;
  for (const [chord, effect] of [['[, ]', /one step/], ['Shift+[, Shift+]', /front/], ['Enter', /middle/], ['Mod+/', /command/], ['?', /shortcuts/]]) {
    assert.ok(rows.some(({ keys, effect: description }) => keys === chord && effect.test(description)), chord);
  }
  assert.ok(doc.gaps.some(({ missing, needs }) => missing.includes('Shift+Left') && missing.includes('Shift+Right') && needs.includes('View')));
});

for (const env of [wide, broad]) test('a board of width ' + env.viewport.width + ' uses the whole width where no panel can open, and otherwise stands still when one does', async () => {
  const width = env.viewport.width;
  const source = await seeded({ load: async () => ({ text: fileOf([shape('a', 'rectangle', 0, 0, width - 64, 100)]), version: '1' }) });
  for (const props of ['hasStylePanel={false} defaultTool="rectangle"', 'hasStylePanel={false} hasToolbar={false} hasUndo={false} hasZoomBar={false}']) {
    const screen = await open(source, env, {}, props);
    assert.equal(Math.round(middleOf(screen, 'a')[0]), width / 2, props);
    assert.equal(screen.getByTestId('board-a').props.width, width - 64, props);
  }
  const empty = await blank();
  const screen = await open(empty, env, {}, 'hasStylePanel={false} hasToolbar={false} hasUndo={false} defaultTool="ellipse"');
  screen.press(one(screen, 'Add an ellipse here'));
  await screen.settle();
  assert.deepEqual(middleOf(screen, alive(empty)[0].id).map(Math.round), [width / 2, 350]);
  const screenOf = await open(source, env);
  const place = () => [middleOf(screenOf, 'a'), screenOf.getByTestId('board-a').props.width];
  const before = place();
  assert.ok(before[1] < width - 64, 'clear of where the panel opens');
  await click(screenOf, 'board-a');
  assert.deepEqual(place(), before);
  screenOf.key(screenOf.getByTestId('board-keys'), 'Escape');
  await screenOf.settle();
  assert.deepEqual(place(), before);
  source.close();
  empty.close();
});

test('in RTL a wide drawing stays to the left of the panel, with the selection bar clear of both', async () => {
  const elements = [shape('a', 'rectangle', 0, 0, 100, 500), shape('b', 'rectangle', 900, 0, 100, 500)];
  const source = await seeded({ load: async () => ({ text: fileOf(elements), version: '1' }) });
  const screen = await open(source, { ...broad, direction: 'rtl' });
  await click(screen, 'board-b');
  const [a, b] = ['a', 'b'].map(id => middleOf(screen, id)[0]);
  assert.ok(a < b);
  assert.deepEqual(screen.queryAll(node => ['board-a', 'board-b'].includes(node.testId)).map(node => node.testId), ['board-b', 'board-a']);
  const panel = screen.getByTestId('board-style-panel').parent.parent;
  const panelLeft = broad.viewport.width - 12 - panel.props.width;
  const width = screen.getByTestId('board-b').props.width;
  assert.ok(b + width / 2 < panelLeft, [b, width, panelLeft].join());
  const bar = () => screen.getByTestId('board-selection').parent;
  screen.layout(bar(), { width: 216, height: 44 });
  const room = bar().parent.props;
  const left = room.insetLeft + (room.align === 'start' ? room.width - 216 : 0);
  assert.equal(left + 216, b - width / 2 - 48, JSON.stringify(room));
  assert.ok(left > a + width / 2 && left + 216 < panelLeft);
  source.close();
});

test('at twice the system text size the tools, Find, panel and bottom hint have separate space', async () => {
  const source = await seeded();
  const screen = await open(source, { ...broad, textScale: 2 });
  await click(screen, 'board-login');
  screen.command('Mod+F');
  await screen.settle();
  const top = () => screen.getByTestId('board-tool').parent.parent;
  const find = () => screen.getByTestId('board-find').parent;
  const hint = () => screen.getByTestId('board').children.find(node => node.props.insetBottom === 12 && node.props.align === 'center');
  const [rowHeight, findHeight, hintHeight] = [80, 72, 90];
  screen.layout(top(), { width: 1256, height: rowHeight });
  screen.layout(find(), { width: 1256, height: findHeight });
  screen.layout(hint(), { width: 1256, height: hintHeight });
  const scroll = screen.getByTestId('board-style-panel').parent;
  const panelTop = scroll.parent.parent.props.insetTop;
  assert.ok(panelTop >= 12 + rowHeight + 8 + findHeight);
  assert.ok(scroll.props.maxHeight > 0 && panelTop + scroll.props.maxHeight < 700 - 12 - hintHeight);
  source.close();
});

test('a low board gives the room of the hint to the drawing, and on a phone Find that of the bar beside it', async () => {
  const phone = { sizeClass: 'compact', pointer: 'coarse', viewport: { width: 360, height: 700 } };
  const isThere = (screen, id) => screen.queryAll(node => node.testId === id).length > 0;
  const hasHint = screen => screen.queryAll(node => (node.text ?? '').includes('Tab')).length > 0;
  const source = await seeded();
  const desk = await open(source, broad);
  await click(desk, 'board-login');
  assert.equal(hasHint(desk), true);
  layBoard(desk, 'board', 1280, 180);
  await desk.settle();
  assert.deepEqual([hasHint(desk), isThere(desk, 'board-selection')], [false, true]);

  const hand = await open(source, phone);
  tap(hand, middleOf(hand, 'login'));
  await hand.settle();
  layBoard(hand, 'board', 360, 180);
  await hand.settle();
  assert.equal(isThere(hand, 'board-selection'), true);
  hand.command('Mod+F');
  await hand.settle();
  assert.deepEqual([isThere(hand, 'board-find'), isThere(hand, 'board-selection')], [true, false]);
  layBoard(hand, 'board', 360, 560);
  await hand.settle();
  assert.equal(isThere(hand, 'board-selection'), true, 'once the keyboard is gone both are there');
  source.close();
});

test('every button is one stop with a name, in the bars, the panel and beside a selection', async () => {
  const PRESSED = new Set(['button', 'input', 'textarea']);
  const wrong = screen => screen.queryAll(node => node.tag === 'button').flatMap(node => {
    const inner = [];
    const walk = each => (each.children ?? []).forEach(child => { if (PRESSED.has(child.tag)) inner.push(child.testId ?? child.tag); walk(child); });
    walk(node);
    const says = each => (each.text ?? '') + (each.children ?? []).map(says).join('');
    return [...inner.map(id => `${id} is in another button`), ...(node.props.ariaLabel || says(node).trim() ? [] : [`${node.testId ?? 'a button'} has no name`])];
  });
  for (const env of [broad, wide, { sizeClass: 'compact', pointer: 'coarse', viewport: { width: 390, height: 700 } }]) {
    const source = await seeded();
    const screen = await open(source, env);
    assert.deepEqual(wrong(screen), [], `${env.viewport.width}`);
    tap(screen, middleOf(screen, 'login'));
    await screen.settle();
    assert.deepEqual(wrong(screen), [], `${env.viewport.width}, with a selection`);
    source.close();
  }
});
