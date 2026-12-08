import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample } from '../testing/harness.mjs';
// A wire prop as text, to match against: a structured one is its JSON.
const text = value => typeof value === 'string' ? value : JSON.stringify(value);

test('Actions: a toolbar named by its label; the buttons keep a gap, their own variants and their presses', async () => {
  const screen = await renderExample('ButtonGroup/ButtonGroup', 'Actions');
  const group = screen.getByTestId('actions');
  assert.equal(group.props.role, 'toolbar');
  assert.equal(group.props.ariaLabel, 'Draft actions');
  assert.equal(group.props.gap, 8);
  assert.deepEqual(group.children.map(button => button.props.ariaLabel), ['Discard', 'Save', 'Publish']);
  assert.equal(screen.getByTestId('publish').props.background, 'accent-solid');
  assert.equal(screen.getByTestId('save').props.radius, 10, 'apart, each button keeps its own corners');
  screen.press(screen.getByTestId('publish'));
  assert.equal(textOf(screen.getByTestId('outcome')), 'Published');
});

test('Attached: no gap, shared edges, and only the group\'s two ends are round', async () => {
  const screen = await renderExample('ButtonGroup/ButtonGroup', 'Attached');
  assert.equal(screen.getByTestId('history').props.columnGap, 0);
  const [undo, redo, reset] = ['undo', 'redo', 'reset'].map(id => screen.getByTestId(id));
  const round = button => JSON.stringify(['radiusStartStart', 'radiusStartEnd', 'radiusEndEnd', 'radiusEndStart'].map(corner => button.props[corner] ?? 0));
  assert.equal(round(redo), '[0,0,0,0]', 'a middle button is square');
  assert.equal(round(undo), '[10,0,0,10]', 'the first rounds its start edge');
  assert.equal(round(reset), '[0,10,10,0]', 'the last rounds its end edge');
  assert.notEqual(round(undo), '[0,0,0,0]');
  assert.notEqual(round(reset), '[0,0,0,0]');
  assert.notEqual(round(undo), round(reset), 'the first rounds its start edge, the last its end edge');
  assert.equal(redo.props.marginInlineStart, -1, 'neighbours overlap by their edge, so it is drawn once');
  assert.equal(undo.props.marginInlineStart ?? 0, 0);
  assert.ok(undo.children.some(child => child.tag === 'vector'), 'a start icon by name');
  assert.match(text(redo.props.stateStyles?.focusVisible.ring), /"inner":\{"width":2,"color":"focus"\}/, 'the focus ring is inside the button, where a neighbour cannot cover it');
  assert.doesNotMatch(text(redo.props.stateStyles?.focusVisible.ring), /outer/);
});

test('the group gives its buttons a variant, a size and a disabled state; a button that sets its own keeps it', async () => {
  const icons = await renderExample('ButtonGroup/ButtonGroup', 'IconsAttached');
  const out = icons.getByTestId('zoom-out');
  assert.deepEqual([out.props.background, out.props.width, out.props.ariaLabel], ['surface', 40, 'Zoom out']);
  const sizes = await renderExample('ButtonGroup/ButtonGroup', 'Sizes');
  assert.deepEqual([sizes.getByTestId('small-day').props.minHeight, sizes.getByTestId('large-day').props.minHeight], [32, 48]);
  const disabled = await renderExample('ButtonGroup/ButtonGroup', 'StateDisabled');
  assert.equal(disabled.getByTestId('disabled-undo').props.onClick, undefined, 'the group disables its buttons');
  const actions = await renderExample('ButtonGroup/ButtonGroup', 'Actions');
  assert.equal(actions.getByTestId('discard').props.background, '#00000000', 'its own ghost variant');
});

test('Toolbar: quiet icon buttons, a hairline between clusters, and the labelled action in the end lane, all in one toolbar', async () => {
  const screen = await renderExample('ButtonGroup/ButtonGroup', 'Toolbar');
  const group = screen.getByTestId('message');
  const buttons = group.children.filter(child => child.props.ariaHidden !== 1);
  assert.deepEqual(buttons.map(button => button.props.ariaLabel), ['Reply', 'Forward', 'Delete', 'Archive']);
  assert.deepEqual(buttons.slice(0, 3).map(button => [button.props.width, button.props.background]), [[32, '#00000000'], [32, '#00000000'], [32, '#00000000']]);
  const [divider, spacer] = group.children.filter(child => child.props.ariaHidden === 1);
  assert.deepEqual([divider.props.width, group.children.indexOf(divider)], [1, 2], 'a hairline after Forward');
  assert.equal(spacer.props.grow, 1, 'the spacer takes the free length');
  assert.equal(group.props.alignSelf, 'stretch', 'so the group runs the length of its row');
});

test('An attached group too long for one line comes apart, each button rounded with a gap, and joins again once it fits', async () => {
  const screen = await renderExample('ButtonGroup/ButtonGroup', 'Attached');
  const group = () => screen.getByTestId('history');
  const round = id => ['radiusStartStart', 'radiusStartEnd', 'radiusEndEnd', 'radiusEndStart'].map(corner => screen.getByTestId(id).props[corner] ?? screen.getByTestId(id).props.radius ?? 0);
  // Joined, three buttons need 300 pt on one line; the card gives 200.
  screen.layout(group(), { width: 200, height: 92, minContentWidth: 100, maxContentWidth: 300 });
  assert.equal(group().props.columnGap ?? group().props.gap, 8, 'apart: a gap between buttons');
  assert.deepEqual(round('redo'), [10, 10, 10, 10], 'the middle button is whole');
  assert.equal(screen.getByTestId('redo').props.marginInlineStart ?? 0, 0, 'no overlap');
  // Apart its one line is 300 + two 9 pt joins; at 310 joined it fits (300), apart it would not (318).
  screen.layout(group(), { width: 310, height: 92, minContentWidth: 100, maxContentWidth: 318 });
  assert.equal(group().props.columnGap, 0, 'joined again');
  assert.deepEqual(round('redo'), [0, 0, 0, 0]);
  // Joined and fitting, it stays joined.
  screen.layout(group(), { width: 300, height: 40, minContentWidth: 100, maxContentWidth: 300 });
  assert.equal(group().props.columnGap, 0);
});

test('At large text: a group wraps rather than run past its card, attached or apart, and its buttons keep their labels whole', async () => {
  for (const [example, id, gaps] of [['Attached', 'history', [0, 8]], ['Actions', 'actions', [8, 8]]]) {
    const screen = await renderExample('ButtonGroup/ButtonGroup', example);
    const group = screen.getByTestId(id);
    assert.deepEqual([group.props.flexWrap, group.props.maxWidthPercent, group.props.columnGap ?? group.props.gap, group.props.rowGap ?? group.props.gap], ['wrap', 100, ...gaps], example);
    assert.ok(group.children.every(button => button.props.shrink === 0), example);
  }
  const toolbar = await renderExample('ButtonGroup/ButtonGroup', 'Toolbar');
  assert.equal(toolbar.getByTestId('message').props.flexWrap, 'wrap', 'a toolbar with lanes wraps too');
});

test('Vertical: a column whose attached buttons join top to bottom, rounded only at its two ends', async () => {
  const screen = await renderExample('ButtonGroup/ButtonGroup', 'Vertical');
  const group = screen.getByTestId('arrange');
  assert.deepEqual([group.props.role, group.props.flexDirection, group.props.align], ['toolbar', 'column', 'stretch']);
  const [front, back, last] = ['front', 'back', 'group'].map(id => screen.getByTestId(id).props);
  assert.deepEqual([front.radiusTopLeft, front.radiusBottomLeft], [front.radiusTopLeft, 0]);
  assert.ok(front.radiusTopLeft > 0);
  assert.deepEqual([back.radiusTopLeft, back.radiusBottomLeft, back.marginTop], [0, 0, -1]);
  assert.ok(last.radiusBottomLeft > 0 && last.radiusTopLeft === 0);
});

test('Overflow: too long for its line, buttons move from the end into a More menu one at a time, and come back once there is room', async () => {
  const screen = await renderExample('ButtonGroup/ButtonGroup', 'Overflow');
  const group = () => screen.getByTestId('style');
  const inRow = () => group().children.map(node => node.props.ariaLabel);
  const box = maxContentWidth => ({ width: 300, height: 40, minContentWidth: 60, maxContentWidth });
  assert.deepEqual(inRow(), ['Bold', 'Italic', 'Underline', 'Strikethrough', 'Code', 'Clear formatting']);
  // Each layout reads the line as the row now draws it.
  for (const width of [520, 440, 360]) screen.layout(group(), box(width));
  assert.deepEqual(inRow(), ['Bold', 'Italic', 'Underline', 'More: Text style']);
  screen.layout(group(), box(290));
  assert.deepEqual(inRow(), ['Bold', 'Italic', 'Underline', 'More: Text style'], 'fits: it stays');
  screen.press(screen.getByTestId('style-more'));
  const menu = screen.getByTestId('style-more-panel');
  const rows = screen.queryAll(node => node.props.role === 'menuitem').filter(node => { for (let at = node; at; at = at.parent) if (at === menu) return true; return false; });
  assert.deepEqual(rows.map(node => node.props.ariaLabel), ['Strikethrough', 'Code', 'Clear formatting']);
  screen.press(screen.getByTestId('clear'));
  assert.ok(screen.queryAll(node => textOf(node) === 'Cleared formatting').length > 0, 'a row runs its button\'s action');
  // As wide as four buttons needed: the fourth comes back; five needed more, so it stops there.
  screen.layout(group(), { ...box(290), width: 400 });
  screen.layout(group(), { ...box(360), width: 400 });
  assert.deepEqual(inRow(), ['Bold', 'Italic', 'Underline', 'Strikethrough', 'More: Text style']);
});
