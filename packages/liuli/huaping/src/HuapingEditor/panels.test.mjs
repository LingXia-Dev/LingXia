// The style panel, the rail, the bar beside the selection and what things are called, each on a page of its own.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderPage } from '../testing/harness.mjs';
import { byId, flow, shape } from '../testing/make.mjs';

const SHAPE = { hasColor: true, hasFill: true, hasStroke: true, hasCorners: true, hasText: true, hasAlign: false, hasArrow: false, isPen: false };
const ARROW = { ...SHAPE, hasFill: false, hasCorners: false, hasArrow: true };
const TEXT = { ...SHAPE, hasFill: false, hasStroke: false, hasCorners: false, hasAlign: true };
const STYLE = { strokeColor: '#1e1e1e', backgroundColor: '#a5d8ff', fillStyle: 'solid', strokeWidth: 2, strokeStyle: 'solid', roughness: 1, opacity: 100, rounded: true, fontFamily: 'hand', fontSize: 20, textAlign: 'left', startArrowhead: null, endArrowhead: 'arrow', arrowKind: 'curved' };

/** A panel that takes its own changes, and writes down each. `next` swaps what is selected, `S` and `G` do what the keys do. */
const panel = ({ rows = SHAPE, style = STYLE, props = '', language = 'en', part = 'StylePanel'} = {}) =>
  renderPage(
    linked => `import { useLocal } from '@lingxia/view';
import { StylePanel, StyleRail } from ${JSON.stringify(`${linked}/src/HuapingEditor/StylePanel`)};
void [StylePanel, StyleRail];
export function render() {
  const style = useLocal<any>(${JSON.stringify(style)});
  const at = useLocal(0);
  const log = useLocal('');
  const palette = useLocal<any>(null);
  return <page>
    <button data-testid="next" onClick={() => at.set(at.value + 1)}><text>next</text></button>
    <button data-testid="S" onClick={() => palette.set('stroke')}><text>S</text></button>
    <button data-testid="G" onClick={() => palette.set('fill')}><text>G</text></button>
    <text data-testid="palette">{String(palette.value)}</text>
    <text data-testid="log">{log.value}</text>
    <${part} key={at.value} value={style.value} rows={${JSON.stringify(rows)}} isDark={false} hear={() => {}} onChange={change => { style.set({ ...style.value, ...change }); log.set(JSON.stringify(change)); }} testId="p" ${props} />
  </page>;
}
`,
    { env: { language, sizeClass: 'regular', pointer: 'fine', viewport: { width: 1280, height: 800 } } },
  );
const has = (screen, id) => screen.queryAll(node => node.testId === id).length > 0;
const named = (screen, label) => screen.queryAll(node => node.props.ariaLabel === label)[0];
const wordsOf = node => (node.text ?? '') + (node.children ?? []).map(wordsOf).join('');
const logged = screen => JSON.parse(wordsOf(screen.getByTestId('log')) || 'null');
const press = (screen, id) => screen.press(screen.getByTestId(id));
const shows = (screen, label) => screen.queryAll(node => node.props.ariaLabel === label).length > 0;

test('the everyday rows show, the rest waits behind More, which stays open for the next selection', async () => {
  const screen = await panel();
  for (const label of ['Stroke', 'Fill', 'Line width', 'Line style']) assert.ok(shows(screen, label), label);
  for (const label of ['Fill pattern', 'Hand-drawn look', 'Corners', 'Font', 'Opacity']) assert.ok(!shows(screen, label), label);
  press(screen, 'p-more');
  for (const label of ['Fill pattern', 'Hand-drawn look', 'Corners', 'Font', 'Opacity']) assert.ok(shows(screen, label), label);
  press(screen, 'next');
  assert.ok(shows(screen, 'Corners'), 'another selection finds it open');
  press(screen, 'p-more');
  press(screen, 'next');
  assert.ok(!shows(screen, 'Corners'), 'and closed once it was closed');
});

test('a text shows its lettering first and needs no More', async () => {
  const screen = await panel({ rows: TEXT });
  for (const label of ['Color', 'Font', 'Text size', 'Text alignment', 'Opacity']) assert.ok(shows(screen, label), label);
  assert.ok(!has(screen, 'p-more'));
});

test('each end of an arrow names what is there and takes another head', async () => {
  const screen = await panel({ rows: ARROW });
  assert.equal(screen.getByTestId('p-startHead').props.ariaLabel, 'Start: Nothing');
  press(screen, 'p-startHead');
  press(screen, 'p-startHead-triangle');
  assert.deepEqual(logged(screen), { startArrowhead: 'triangle' });
  assert.equal(screen.getByTestId('p-startHead').props.ariaLabel, 'Start: Triangle');
  press(screen, 'p-startHead');
  press(screen, 'p-startHead-none');
  assert.deepEqual(logged(screen), { startArrowhead: null });
});

test('the plus offers every shade by name, the drawing\'s own colors, and a code', async () => {
  const screen = await panel({ props: `used={['#1e1e1e', '#a5d8ff', '#123456']}` });
  press(screen, 'p-stroke-more');
  press(screen, 'p-stroke-blue-3');
  assert.deepEqual(logged(screen), { strokeColor: '#4dabf7' });
  assert.ok(screen.getByTestId('p-stroke-blue-3').props.ariaSelected && shows(screen, 'Blue, 3 of 5'), 'read out, and marked as chosen');
  assert.equal(screen.getByTestId('p-stroke-used-1').props.ariaLabel, 'Color #123456');
  assert.ok(!has(screen, 'p-stroke-used-2'), 'what the panel offers anyway is not offered twice');
  press(screen, 'p-stroke-used-1');
  assert.deepEqual(logged(screen), { strokeColor: '#123456' });
  screen.type(screen.getByTestId('p-stroke-code'), 'F0A');
  screen.submit(screen.getByTestId('p-stroke-code'));
  assert.deepEqual(logged(screen), { strokeColor: '#ff00aa' });
  screen.type(screen.getByTestId('p-stroke-code'), 'nonsense');
  screen.submit(screen.getByTestId('p-stroke-code'));
  assert.deepEqual(logged(screen), { strokeColor: '#ff00aa' }, 'what is no color changes nothing');
});

test('on a dark board a shade shows as the drawing will show it, and is stored as it is', async () => {
  const [light, dark] = [await panel(), await panel({ props: 'isDark' })];
  const shade = screen => {
    press(screen, 'p-fill-more');
    return screen.getByTestId('p-fill-violet-2').children[0].props.background;
  };
  assert.notEqual(shade(light), shade(dark));
  press(dark, 'p-fill-violet-2');
  assert.deepEqual(logged(dark), { backgroundColor: '#d0bfff' });
});

test('a press on the panel leaves the words being written open', async () => {
  const screen = await panel({ rows: ARROW });
  press(screen, 'p-more');
  const buttons = screen.queryAll(node => node.tag === 'button' && (node.testId ?? 'p').startsWith('p'));
  const letting = buttons.filter(node => !node.props.keepFocus).map(node => node.props.ariaLabel);
  assert.deepEqual(letting, ['More colors'], 'only the one that opens a field');
});

test('on the rail a mixed fill does not pass for none', async () => {
  const [mixed, none] = [await panel({ part: 'StyleRail', props: 'height={400}', style: { ...STYLE, backgroundColor: undefined } }), await panel({ part: 'StyleRail', props: 'height={400}', style: { ...STYLE, backgroundColor: 'transparent' } })];
  assert.equal(mixed.getByTestId('p-fill').props.ariaLabel, 'Fill: Mixed');
  assert.equal(none.getByTestId('p-fill').props.ariaLabel, 'Fill');
  assert.notDeepEqual(mixed.getByTestId('p-fill').children[0].props, none.getByTestId('p-fill').children[0].props);
});

test('a key opens the palette on the chosen color, and the page hears it close', async () => {
  const screen = await panel({ props: 'palette={palette}', style: { ...STYLE, backgroundColor: '#a5d8ff' } });
  press(screen, 'G');
  assert.equal(screen.getByTestId('p-fill-blue-2').props.ariaSelected, 1);
  assert.ok(!has(screen, 'p-stroke-blue-2'), 'one at a time');
  press(screen, 'p-fill-red-2');
  assert.deepEqual(logged(screen), { backgroundColor: '#ffc9c9' });
  screen.escape();
  assert.ok(!has(screen, 'p-fill-blue-2'));
  assert.equal(wordsOf(screen.getByTestId('palette')), 'null');
});

test('on the rail a key opens the colors beside their button', async () => {
  const screen = await panel({ part: 'StyleRail', props: 'height={400} palette={palette}' });
  press(screen, 'S');
  assert.ok(has(screen, 'p-stroke-red'));
  assert.equal(screen.getByTestId('p-color').props.ariaExpanded, 1);
  assert.ok(!has(screen, 'p-stroke-red-2'), 'the row, not the palette behind its plus');
  screen.escape();
  assert.equal(wordsOf(screen.getByTestId('palette')), 'null');
});

test('the label of a shape is placed across and up and down', async () => {
  const screen = await panel({ rows: { ...SHAPE, hasAlign: true, hasVertical: true }, style: { ...STYLE, textAlign: 'center', verticalAlign: 'middle' } });
  assert.ok(!shows(screen, 'Vertical text alignment'), 'not an everyday matter');
  press(screen, 'p-more');
  screen.press(named(screen, 'Bottom'));
  assert.deepEqual(logged(screen), { verticalAlign: 'bottom' });
  screen.press(named(screen, 'Right'));
  assert.deepEqual(logged(screen), { textAlign: 'right' });
  assert.ok(screen.getByText('Right · Bottom'));
});

test('a shape becomes another kind; without the prop nothing offers it', async () => {
  const screen = await panel({ props: `shape={{ value: undefined, onChange: type => log.set(JSON.stringify(type)) }}` });
  assert.equal(named(screen, 'Diamond').props.ariaChecked ?? 0, 0, 'mixed kinds mark none');
  screen.press(named(screen, 'Diamond'));
  assert.equal(logged(screen), 'diamond');
  assert.ok(!shows(await panel(), 'Diamond'));
});

/** Any page of this package's own parts. */
const page = (imports, body) => renderPage(linked => `${imports(linked)}\nexport function render() { return <page>${body}</page>; }\n`);

test('a picture is cropped from its bar', async () => {
  const bar = actions => renderPage(linked => `import { useLocal } from '@lingxia/view';
import { SelectionBar } from ${JSON.stringify(`${linked}/src/HuapingEditor/SelectionBar`)};
export function render() {
  const log = useLocal('');
  return <page><text data-testid="log">{log.value}</text><SelectionBar count={1} actions={${actions}} testId="b" /></page>;
}
`);
  const screen = await bar(`{ crop: () => log.set('"cropped"') }`);
  press(screen, 'b-crop');
  assert.equal(logged(screen), 'cropped');
  assert.ok(!has(await bar('{}'), 'b-crop'));
});

test('the list tells the long step with its keys', async () => {
  const screen = await page(linked => `import { ShortcutsDialog } from ${JSON.stringify(`${linked}/src/HuapingEditor/ShortcutsDialog`)};`, `<ShortcutsDialog offered={['select']} onOpenChange={() => {}} testId="h" />`);
  const row = label => wordsOf(screen.getByText(label).parent).replace(label, '');
  assert.equal(row('Zoom in'), '+');
  assert.match(row('Move further'), /^(Shift|⇧)↑↓$/);
});

test('an arrow is read by what it joins, then by its own words', async () => {
  const label = { ...byId(flow(), 'login-text'), id: 'says', containerId: 'arrow', originalText: 'if valid', text: 'if valid' };
  const { elements } = flow();
  const loose = elements.map(element => (element.id === 'arrow' ? { ...element, id: 'loose', endBinding: null } : element)).find(({ id }) => id === 'loose');
  const read = async all => {
    const screen = await page(linked => `import { namesOf } from ${JSON.stringify(`${linked}/src/internal/names`)};\nconst all = ${JSON.stringify(all)} as any;`, `<text data-testid="names">{all.filter((each: any) => each.type === 'arrow').map(namesOf(all)).join('|')}</text>`);
    return wordsOf(screen.getByTestId('names'));
  };
  assert.equal(await read([...elements, loose]), 'Arrow from Login to Session|Arrow');
  assert.equal(await read([...elements, label]), 'Arrow from Login to Session: if valid');
  assert.equal(await read(elements.filter(({ id }) => id !== 'login-text')), 'Arrow from Rectangle to Session');
});

/** A selection of 100 by 60 at `x`, `y` on a board of 1000 by 700 with bars of 60 around it, among `busy` boxes; `down` moves it by 6. */
const beside = async ({ x = 450, y = 300, busy = [], props = '', isLaidOut = true } = {}) => {
  const screen = await renderPage(
    linked => `import { useLocal } from '@lingxia/view';
import { BesideSelection } from ${JSON.stringify(`${linked}/src/HuapingEditor/BesideSelection`)};
const live = { current: { elements: [], marquee: null } } as any;
export function render() {
  const camera = useLocal<any>(null);
  const step = useLocal(0);
  const y = useLocal(${y});
  return <page>
    <button data-testid="down" onClick={() => y.set(y.value + 6)}><text>down</text></button>
    <BesideSelection box={{ x: ${x}, y: y.value, width: 100, height: 60 }} camera={camera} rest={{ x: 0, y: 0, zoom: 1 }} size={{ width: 1000, height: 700 }} inset={{ top: 60, right: 60, bottom: 60, left: 60 }} live={live} step={step} elements={${JSON.stringify(busy.map((box, i) => shape(`busy${i}`, 'rectangle', box.x, box.y, box.width, box.height)))}} selected={new Set()} ${props} bar={{ count: 1, actions: { duplicate() {}, remove() {} }, testId: 'bar' }} />
  </page>;
}
`,
  );
  if (isLaidOut) screen.layout(screen.getByTestId('bar').parent, { width: 240, height: 42 });
  return screen;
};
const placed = screen => screen.getByTestId('bar').parent.parent;
const topOf = screen => placed(screen).props.insetTop;

test('the bar stands above the selection, else below, else beside it, else at the bottom', async () => {
  const above = [{ x: 380, y: 200, width: 240, height: 50 }];
  const below = { x: 380, y: 420, width: 240, height: 50 };
  const end = { x: 620, y: 300, width: 100, height: 60 };
  const start = { x: 300, y: 300, width: 100, height: 60 };
  const at = async busy => topOf(await beside({ busy }));
  assert.equal(await at([]), 300 - 48 - 42);
  assert.equal(await at(above), 360 + 48);
  const besides = await beside({ busy: [...above, below] });
  assert.equal(topOf(besides), 300 + (60 - 42) / 2);
  assert.equal(placed(besides).props.insetLeft, 550 + 48);
  const before = await beside({ busy: [...above, below, end] });
  assert.equal(placed(before).props.insetLeft + placed(before).props.width, 450 - 48);
  assert.equal(await at([...above, below, end, start]), 700 - 60 - 42);
});

test('the bar shows only once its width is known, where it then stays', async () => {
  const screen = await beside({ x: 80, isLaidOut: false });
  assert.ok(placed(screen).props.insetLeft + placed(screen).props.width < 0);
  const lay = width => screen.layout(screen.getByTestId('bar').parent, { width, height: 42 });
  lay(304);
  const { insetLeft, width } = placed(screen).props;
  assert.equal(insetLeft + (width - 304) / 2, 60, 'it begins where the board does, whatever was expected of its width');
  lay(300);
  assert.equal(placed(screen).props.insetLeft + (width - 300) / 2, 60);
});

test('panning keeps the selection bar clear of its neighbors without reading distant shapes again', async () => {
  const screen = await renderPage(linked => `import { useLocal } from '@lingxia/view';
import { BesideSelection } from ${JSON.stringify(`${linked}/src/HuapingEditor/BesideSelection`)};
import { idle } from ${JSON.stringify(`${linked}/src/edit/act`)};
import { newShape } from ${JSON.stringify(`${linked}/src/edit/create`)};
let visits = 0;
const box = { x: 450, y: 300, width: 100, height: 60 };
const on = newShape('rectangle', box);
const selected = new Set([on.id]);
const elements = [on, newShape('rectangle', { ...box, y: 200 }), newShape('rectangle', { ...box, y: 500 }), {
  ...newShape('rectangle', { ...box, x: 9000 }),
  get isDeleted() { visits++; return false; },
}];
export function render() {
  const rest = { x: 0, y: 0, zoom: 1, drawnAt: 1 };
  const camera = useLocal(rest);
  const step = useLocal(0);
  const reads = useLocal(0);
  return <page>
    <button data-testid="pan" onClick={() => { visits = 0; camera.set({ ...rest, y: 80 }); }}><text>Pan</text></button>
    <button data-testid="count" onClick={() => reads.set(visits)}><text>{String(reads.value)}</text></button>
    <BesideSelection box={box} camera={camera} rest={rest} size={{ width: 1000, height: 700 }} inset={{ top: 60, right: 60, bottom: 60, left: 60 }} isCoarse={false} live={{ current: idle }} step={step} elements={elements} selected={selected} bar={{ count: 1, actions: { duplicate() {}, remove() {} }, testId: 'bar' }} />
  </page>;
}
`);
  assert.equal(topOf(screen), 408);
  press(screen, 'pan');
  assert.equal(topOf(screen), 488);
  press(screen, 'count');
  assert.equal(wordsOf(screen.getByTestId('count')), '0');
});

test('a frame around the selection is no hindrance, a notice is', async () => {
  const frame = await beside({ busy: [{ x: 100, y: 100, width: 800, height: 500 }] });
  assert.equal(topOf(frame), 210);
  const notice = await beside({ y: 180, props: 'taken={[{ x: 200, y: 60, width: 600, height: 60 }]}' });
  assert.equal(topOf(notice), 240 + 48);
});

test('at the bottom it stands over the hint line', async () => {
  const wall = [[380, 200], [380, 420], [620, 300], [100, 300]].map(([x, y]) => ({ x, y, width: 300, height: 60 }));
  const screen = await beside({ busy: wall, props: `taken={[{ x: 400, y: 610, width: 200, height: 24 }]}` });
  assert.equal(topOf(screen), 610 - 8 - 42);
});

test('a small move does not make it jump: it keeps its place while that is clear, and leaves the bottom only for room to spare', async () => {
  const over = { x: 380, y: 100, width: 240, height: 112 };
  const below = await beside({ busy: [over] });
  assert.equal(topOf(below), 300 + 60 + 48);
  press(below, 'down');
  assert.equal(topOf(below), 306 + 60 + 48, 'though above would do now');
  const wall = [over, ...[[380, 420], [620, 300], [100, 300]].map(([x, y]) => ({ x, y, width: 300, height: 60 }))];
  const docked = await beside({ busy: wall });
  press(docked, 'down');
  assert.equal(topOf(docked), 700 - 60 - 42, 'above would just do');
  press(docked, 'down');
  press(docked, 'down');
  assert.equal(topOf(docked), 318 - 48 - 42);
});

test('each named stroke and fill has the same name in the row and the full palette in both languages', async () => {
  for (const [language, names] of [
    ['en', ['Red', 'Rust', 'Yellow', 'Green', 'Teal', 'Blue', 'Violet', 'Pink', 'Peach', 'Cream', 'Mint', 'Aqua', 'Sky', 'Lilac']],
    ['zh-CN', ['红色', '铁锈红', '黄色', '绿色', '青色', '蓝色', '紫色', '粉色', '蜜桃色', '奶油黄', '薄荷绿', '水蓝', '天蓝', '淡紫']],
  ]) {
    const screen = await panel({ language });
    press(screen, 'p-stroke-more');
    const name = id => screen.getByTestId('p-' + id).props.ariaLabel;
    const hues = ['red', 'orange', 'yellow', 'green', 'teal', 'blue', 'violet'];
    assert.equal(name('stroke-ink'), name('stroke-gray-5'));
    for (const [i, hue] of hues.entries()) {
      const stroke = hue === 'orange' ? 'rust' : hue;
      const fill = ['pink', 'peach', 'cream', 'mint', 'aqua', 'sky', 'lilac'][i];
      assert.equal(name('stroke-' + stroke), names[i]);
      assert.equal(name('stroke-' + hue + '-5'), names[i]);
      assert.equal(name('fill-' + fill), names[i + 7]);
      assert.equal(name('stroke-' + hue + '-2'), names[i + 7]);
    }
  }
});
