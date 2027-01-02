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
  assert.equal(screen.getByTestId('live-split-aside').props.width, 300);
});

test('Split tabletop fold: places primary on upper leaf and aside on lower leaf', async () => {
  const screen = await renderExample('Split/Split', 'LiveStreamSplit', tabletopFold);
  assert.equal(screen.getByTestId('live-split').props.flexDirection, 'column');
  // 784 tall: the lower leaf runs from the crease's far edge (380 + 24) to the bottom.
  assert.equal(screen.getByTestId('live-split-aside').props.height, 784 - 380 - 24);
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
  assert.equal(aside().props.width, 300);
  assert.equal(handle().props.ariaLabel, 'Resize Comments');
  assert.equal(handle().props.cursor, 'col-resize', 'a mouse over the edge shows the resize arrows');
  const at = { width: 12, height: 400, y: 100 };
  screen.pointer(handle(), { ...at, phase: 'down', x: 6, pointerType: 'mouse' });
  screen.pointer(handle(), { ...at, phase: 'move', x: -54, pointerType: 'mouse' });
  assert.equal(aside().props.width, 360, 'a drag toward the main content widens the aside');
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
