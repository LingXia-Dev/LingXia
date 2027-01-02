import { scrollPanes } from '../testing/paneScroll.mjs';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderExample, renderPage } from '../testing/harness.mjs';
import { textOf } from '@lingxia/view/testing/wire';
// Wire props arrive decoded, built in the page's realm; this copies them into the test's.
const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));

const regularWide = { env: { sizeClass: 'regular', viewport: { width: 1024, height: 768 } } };
const tabletopFold = {
  env: {
    sizeClass: 'regular',
    viewport: { width: 868, height: 784 },
    hinge: { x: 0, y: 380, width: 868, height: 24, orientation: 'horizontal', posture: 'half-opened' },
  },
};
const compact = { env: { sizeClass: 'compact', viewport: { width: 393, height: 852 } } };

test('Split regular: docks companion aside at inline end', async () => {
  const screen = await renderExample('Split/Split', 'LiveStreamSplit', regularWide);
  assert.equal(screen.getByTestId('live-split').props.flexDirection, 'row');
  assert.equal(screen.getByTestId('live-split-aside').props.width, 320);
});

test('Split tabletop fold: places primary on upper leaf and aside on lower leaf', async () => {
  const screen = await renderExample('Split/Split', 'LiveStreamSplit', tabletopFold);
  assert.equal(screen.getByTestId('live-split').props.flexDirection, 'column');
  // 784 tall: the lower leaf runs from the crease's far edge (380 + 24) to the bottom.
  assert.equal(screen.getByTestId('live-split-aside').props.height, 380);
});

test('A half-open Split keeps its tabletop seam with 16 pt padding on both sides', async () => {
  const screen = await renderExample('Split/Split', 'LiveStreamSplit', tabletopFold);
  screen.layout(screen.getByTestId('live-split'), { width: 868 - 2 * 16, height: 784 });
  const root = screen.getByTestId('live-split');
  assert.equal(root.props.flexDirection, 'column');
  assert.equal(root.children[1].props.height, 24);
  assert.equal(screen.getByTestId('live-split-aside').props.height, 380);
});

test('Split compact="sheet": hides inline aside and opens a bottom sheet on trigger press', async () => {
  const screen = await renderExample('Split/Split', 'DocumentSheetSplit', compact);
  assert.equal(screen.queryAll(n => n.testId === 'doc-split-aside').length, 0);
  screen.press(screen.getByTestId('doc-open-comments'));
  assert.ok(screen.getByTestId('doc-split-sheet'));
});

test('Split compact="sheet" opens its sheet full, so a reply field at the aside\'s bottom is in view', async () => {
  const screen = await renderExample('Split/Split', 'DocumentSheetSplit', compact);
  screen.press(screen.getByTestId('doc-open-comments'));
  const drag = wire(screen.getByTestId('doc-split-sheet').props.drag);
  assert.deepEqual([drag.points, drag.index], [[0, '45%', '100%'], 0]);
  assert.ok(screen.getByTestId('doc-reply'));
});

test('The aside is a group named by asideLabel; on a phone its sheet takes the same name', async () => {
  const wide = await renderExample('Split/Split', 'LiveStreamSplit', regularWide);
  const aside = wide.getByTestId('live-split-aside');
  assert.deepEqual([aside.props.role, aside.props.ariaLabel], ['group', 'Live chat']);
  const screen = await renderExample('Split/Split', 'DocumentSheetSplit', compact);
  screen.press(screen.getByTestId('doc-open-comments'));
  assert.equal(screen.getByTestId('doc-split-sheet').props.ariaLabel, 'Comments');
});

test('the sheet is named by asideLabel and draws no title of its own: the companion\'s heading is the one shown', async () => {
  const screen = await renderExample('Split/Split', 'DocumentSheetSplit', compact);
  screen.press(screen.getByTestId('doc-open-comments'));
  const sheet = screen.getByTestId('doc-split-sheet');
  assert.equal(sheet.props.ariaLabel, 'Comments');
  const headings = [];
  const walk = node => { if (node?.props?.role === 'heading') headings.push(textOf(node)); (node?.children ?? []).forEach(walk); };
  walk(sheet);
  assert.deepEqual(headings, ['Comments'], 'one heading, the companion\'s own');
});


test("Resizable: the aside's edge drags its width between its bounds, steps with the keys, and reports where it ended", async () => {
  const screen = await renderExample('Split/Split', 'Resizable', regularWide);
  screen.layout(screen.getByTestId('resizable'), { width: 900, height: 400 });
  const handle = () => screen.getByTestId('resizable-handle');
  const aside = () => screen.getByTestId('resizable-aside');
  assert.equal(aside().props.width, 360);
  assert.equal(handle().props.ariaLabel, 'Resize Comments');
  assert.equal(handle().props.cursor, 'col-resize', 'a mouse over the edge shows the resize arrows');
  const at = { width: 12, height: 400, y: 100 };
  screen.pointer(handle(), { ...at, phase: 'down', x: 6, pointerType: 'mouse' });
  screen.pointer(handle(), { ...at, phase: 'move', x: -54, pointerType: 'mouse' });
  assert.equal(aside().props.width, 420, 'a drag toward the main content widens the aside');
  screen.pointer(handle(), { ...at, phase: 'move', x: -900, pointerType: 'mouse' });
  assert.equal(aside().props.width, 480, 'no wider than its bound');
  screen.pointer(handle(), { ...at, phase: 'up', x: 206, pointerType: 'mouse' });
  assert.ok(screen.getByText('Comments kept at 240 pt'), 'no narrower than its bound, reported on release');
  screen.adjust(handle(), 'increment');
  assert.equal(aside().props.width, 256, 'a key steps it by 16 pt');
});

test('The panes show the floor of their page, so a Split in a sheet is no other color than the sheet', async () => {
  const screen = await renderExample('Split/Split', 'Resizable', regularWide);
  for (const part of ['resizable', 'resizable-primary', 'resizable-aside'])
    assert.equal(screen.getByTestId(part).props.background, undefined, part);
});

const editorSplit = mode => `
  import { useElement, useEnv, useLocal } from '@lingxia/view';
  import { Split } from '@liulidesign/core/Split';

  function Pane({ name }) {
    const count = useLocal(0);
    const draft = useLocal('');
    const scroll = useElement();
    const field = useElement();
    return <scroll ref={scroll} data-testid={name + '-scroll'}>
      <view className="h-400" />
      <button data-testid={name} onClick={() => count.set(count.value + 1)}>{count.value}</button>
      <input ref={field} data-testid={name + '-draft'} aria-label={name} bind={draft} />
      <text data-testid={name + '-size'}>{useEnv().sizeClass}</text>
    </scroll>;
  }

  export function render() {
    const open = useLocal(false);
    return <page>
      <button data-testid="open" onClick={() => open.set(true)}>Open</button>
      <Split asideLabel="Notes" aside={<Pane name="aside" />} resizable data-testid="pair"
        ${mode === 'sheet' ? 'compact="sheet" bind={open}' : ''}>
        <Pane name="primary" />
      </Split>
    </page>;
  }`;

function paneState(screen, name) {
  const field = screen.getByTestId(name + '-draft');
  const scroll = screen.getByTestId(name + '-scroll');
  assert.ok(scroll.props.elementId && field.props.elementId);
  return { count: textOf(screen.getByTestId(name)), draft: field.props.inputValue, scroll: scroll.props.elementId, field: field.props.elementId };
}

function edit(screen, name) {
  screen.press(screen.getByTestId(name));
  screen.type(screen.getByTestId(name + '-draft'), name + ' draft');
  return paneState(screen, name);
}

test('Both panes keep edits and element ids through stacking, a vertical hinge and a half-open fold', async () => {
  const screen = await renderPage(editorSplit('stack'), regularWide);
  const primary = edit(screen, 'primary');
  const aside = edit(screen, 'aside');
  const checkScroll = scrollPanes(screen, 73, 128);
  const vertical = { env: {
    ...regularWide.env, direction: 'rtl',
    hinge: { x: 380, y: 0, width: 12, height: 768, orientation: 'vertical', posture: 'flat' },
  } };
  const flat = { env: { ...regularWide.env, hinge: null } };
  for (const [next, primarySize, asideSize] of [
    [compact, 'compact', 'compact'], [flat, 'regular', 'compact'],
    [vertical, 'regular', 'compact'], [flat, 'regular', 'compact'],
    [tabletopFold, 'regular', 'regular'], [flat, 'regular', 'compact'],
  ]) {
    screen.rerender(next);
    checkScroll();
    assert.deepEqual(paneState(screen, 'primary'), primary);
    assert.deepEqual(paneState(screen, 'aside'), aside);
    assert.equal(textOf(screen.getByTestId('primary-size')), primarySize);
    assert.equal(textOf(screen.getByTestId('aside-size')), asideSize);
    assert.equal(screen.queryAll(n => n.testId === 'pair-handle').length, next === flat ? 1 : 0);
    if (next === vertical) {
      assert.equal(screen.getByTestId('pair-aside').props.width, 380);
      assert.equal(screen.getByTestId('pair').children[1].props.width, 12);
    }
  }
});

test('Sheet mode keeps the primary through every layout and mounts the compact aside only while open', async () => {
  const screen = await renderPage(editorSplit('sheet'), regularWide);
  const primary = edit(screen, 'primary');
  const aside = edit(screen, 'aside');
  screen.rerender(tabletopFold);
  assert.deepEqual(paneState(screen, 'aside'), aside);
  assert.deepEqual(paneState(screen, 'primary'), primary);
  screen.rerender({ env: { ...compact.env, hinge: null } });
  assert.deepEqual(paneState(screen, 'primary'), primary);
  assert.equal(screen.queryAll(n => n.testId === 'aside').length, 0);
  screen.press(screen.getByTestId('open'));
  assert.ok(screen.getByTestId('aside'));
  assert.deepEqual(paneState(screen, 'primary'), primary);
  assert.equal(screen.escape('back'), true);
  assert.equal(screen.queryAll(n => n.testId === 'aside').length, 0);
  screen.rerender(regularWide);
  assert.deepEqual(paneState(screen, 'primary'), primary);
});

test('The first frame reserves room for the main pane and sets the aside drag range', async () => {
  for (const direction of ['ltr', 'rtl']) {
    for (const [width, expected] of [[576, undefined], [600, undefined], [640, 280], [680, 320], [920, 320]]) {
      const screen = await renderPage(editorSplit('stack'), { env: { sizeClass: 'regular', viewport: { width, height: 768 }, direction } });
      const aside = screen.getByTestId('pair-aside').props;
      const primary = screen.getByTestId('pair-primary').props;
      assert.deepEqual([primary.flexBasis, primary.shrink, primary.grow, primary.maxWidthPercent], [width === 576 ? 336 : 360, 0, 1, 100]);
      assert.deepEqual([aside.width, aside.shrink, aside.minWidth], [320, 1, 240]);
      const handle = screen.queryAll(n => n.testId === 'pair-handle')[0];
      assert.equal(handle?.props.ariaValueNow, expected);
      assert.equal(textOf(screen.getByTestId('primary-size')), width >= 920 ? 'regular' : 'compact');
    }
  }
});

test('A drag starts at the fitted aside and leaves the primary 360 in either direction', async () => {
  for (const direction of ['ltr', 'rtl']) {
    const screen = await renderPage(editorSplit('stack'), { env: { ...regularWide.env, direction } });
    screen.layout(screen.getByTestId('pair'), { width: 640, height: 768 });
    const edge = () => screen.getByTestId('pair-handle');
    const drag = (phase, x) => screen.pointer(edge(), { phase, x: direction === 'rtl' ? -x : x, y: 50, width: 12, height: 768, pointerType: 'mouse' });
    assert.deepEqual([edge().props.ariaValueNow, edge().props.ariaValueMax], [280, 280]);
    drag('down', 0);
    drag('move', 20);
    assert.equal(screen.getByTestId('pair-aside').props.width, 260);
    drag('up', -400);
    assert.equal(screen.getByTestId('pair-aside').props.width, 280);
  }
});

test('A vertical fold needs 240 on both leaves after the gap and page insets', async () => {
  for (const direction of ['ltr', 'rtl']) {
    const screen = await renderPage(editorSplit('stack'), regularWide);
    for (const [x, fixed] of [[180, false], [756, true], [757, false]]) {
      screen.rerender({ env: {
        ...regularWide.env, direction, insets: { top: 0, right: 16, bottom: 0, left: 0 },
        hinge: { x, y: 0, width: 12, height: 768, orientation: 'vertical', posture: 'flat' },
      } });
      const aside = screen.getByTestId('pair-aside').props;
      const leaf = direction === 'ltr' ? 240 : 756;
      assert.deepEqual([aside.width, aside.shrink], fixed ? [leaf, 0] : [320, 1]);
      assert.equal(screen.getByTestId('pair-primary').props.flexBasis, fixed ? 0 : 360);
      assert.equal(screen.getByTestId('pair').children[1].props.width, fixed ? 12 : 0);
      assert.equal(textOf(screen.getByTestId('aside-size')), fixed && direction === 'rtl' ? 'regular' : 'compact');
      assert.equal(screen.queryAll(n => n.testId === 'pair-handle').length, fixed ? 0 : 1);
    }
  }
});

test('Tabletop uses the leaf width even in a compact scope', async () => {
  const screen = await renderPage(editorSplit('stack'), { env: { ...compact.env, viewport: { width: 820, height: 768 } } });
  const sizes = () => ['primary', 'aside'].map(name => textOf(screen.getByTestId(name + '-size')));
  assert.deepEqual(sizes(), ['compact', 'compact']);
  screen.rerender({ env: { ...tabletopFold.env, sizeClass: 'compact' } });
  assert.deepEqual(sizes(), ['regular', 'regular']);
});

test('A nested Split keeps the regular layout and ignores a vertical page fold after measurement', async () => {
  const screen = await renderPage(editorSplit('sheet'), regularWide);
  const primary = edit(screen, 'primary');
  const aside = edit(screen, 'aside');
  const checkScroll = scrollPanes(screen, 52, 39);
  const root = () => screen.getByTestId('pair');
  assert.equal(root().props.flexDirection, 'row');
  for (const width of [720, 576, 575, 320, 720]) {
    screen.layout(root(), { width, height: 600 });
    assert.equal(root().props.flexDirection, 'row');
    assert.equal(screen.getByTestId('pair-primary').props.flexBasis, Math.min(360, width - 240));
    assert.deepEqual(paneState(screen, 'primary'), primary);
    assert.deepEqual(paneState(screen, 'aside'), aside);
    checkScroll();
  }
  screen.rerender({ env: {
    ...regularWide.env, hinge: { x: 380, y: 0, width: 12, height: 768, orientation: 'vertical', posture: 'flat' },
  } });
  assert.equal(screen.getByTestId('pair-aside').props.width, 320);
  assert.equal(root().children[1].props.width, 0);
});

test('A narrow preference stands, and a custom drag minimum can be below 240', async () => {
  const screen = await renderPage(editorSplit('stack').replace('resizable', 'resizable paneWidth={200} minPaneWidth={180}'), regularWide);
  const edge = () => screen.getByTestId('pair-handle');
  const aside = () => screen.getByTestId('pair-aside').props;
  assert.deepEqual([aside().width, aside().minWidth, edge().props.ariaValueMin], [200, 200, 180]);
  screen.adjust(edge(), 'decrement');
  screen.adjust(edge(), 'decrement');
  assert.deepEqual([aside().width, aside().minWidth], [180, 180]);
});

test('Pressing a squeezed edge keeps the preference and only a drag or step reports whole points', async () => {
  const screen = await renderExample('Split/Split', 'Resizable', regularWide);
  const layout = width => screen.layout(screen.getByTestId('resizable'), { width, height: 400 });
  const edge = () => screen.getByTestId('resizable-handle');
  const pointer = (phase, x) => screen.pointer(edge(), { phase, x, y: 50, width: 12, height: 400, pointerType: 'mouse' });
  layout(640.75);
  pointer('down', 6);
  pointer('move', 6);
  pointer('up', 6);
  assert.equal(screen.queryAll(n => n.tag === 'text' && textOf(n).includes('Comments kept')).length, 0);
  layout(900);
  assert.equal(edge().props.ariaValueNow, 360);
  layout(640.75);
  pointer('down', 6);
  pointer('up', -40);
  assert.ok(screen.getByText('Comments kept at 280 pt'));
  layout(650.75);
  screen.adjust(edge(), 'increment');
  assert.ok(screen.getByText('Comments kept at 290 pt'));
});
