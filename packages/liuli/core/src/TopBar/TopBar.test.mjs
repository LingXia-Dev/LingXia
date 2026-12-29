import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample, renderPage } from '../testing/harness.mjs';

test('Standard: the way back, then the title as a heading, then the actions at the end', async () => {
  const screen = await renderExample('TopBar/TopBar', 'Standard');
  const bar = screen.getByTestId('orders-topbar');
  const [start, end] = bar.children;
  assert.equal(start.children[0], screen.getByTestId('orders-back'));
  const heading = start.children[1];
  assert.deepEqual([heading.props.role, textOf(heading)], ['heading', 'Orders']);
  assert.deepEqual(end.children.map(node => node.props.ariaLabel), ['Filter', 'New order']);
});

test('The start and the end share the room left over, so the center sits at the middle', async () => {
  const screen = await renderExample('TopBar/TopBar', 'WithSearch');
  const [start, center, end] = screen.getByTestId('mail-topbar').children;
  assert.deepEqual([start.props.grow, start.props.flexBasis, end.props.grow, end.props.flexBasis], [1, 0, 1, 0]);
  assert.equal(center.props.minWidth, 0, 'alone on a line it gives way, never runs past the bar');
});

test('WithSearch at large text: the search field takes its own row under the title and the actions', async () => {
  for (const [textScale, isStacked] of [[1.4, false], [2, true]]) {
    const screen = await renderExample('TopBar/TopBar', 'WithSearch', { env: { textScale } });
    const [, second, third] = screen.getByTestId('mail-topbar').children;
    const center = isStacked ? third : second;
    const holds = (node, target) => node === target || (node.children ?? []).some(child => holds(child, target));
    assert.ok(holds(center, screen.getByTestId('mail-search')), `the search field in the center at ${textScale}`);
    assert.equal(center.props.flexBasis, isStacked ? '100%' : undefined, `a full row at ${textScale}`);
  }
});

// The page pads its content by `env.insets`; a bar that added them again would double the gap.
test('Adds no inset of its own at either size', async () => {
  for (const sizeClass of ['compact', 'regular']) {
    const screen = await renderExample('TopBar/TopBar', 'Standard', {
      env: { sizeClass, direction: 'ltr', insets: { top: 0, right: 80, bottom: 0, left: 40 }, viewport: sizeClass === 'compact' ? { width: 393, height: 852 } : { width: 1024, height: 768 } },
    });
    const bar = screen.getByTestId('orders-topbar');
    assert.equal(bar.props.paddingStart ?? bar.props.paddingInlineStart ?? bar.props.paddingLeft, 12, sizeClass);
  }
});

// The capsule floats over the bar's row: its actions must not sit under it.
test('Keeps its actions clear of a floating capsule, on whichever side it floats', async () => {
  const viewport = { width: 393, height: 852 };
  const cases = [
    [{ x: 280, y: 52, width: 98, height: 32 }, 'paddingRight', 393 - 280 + 8],
    [{ x: 12, y: 52, width: 98, height: 32 }, 'paddingLeft', 12 + 98 + 8],
  ];
  for (const [capsule, side, expected] of cases) {
    const bar = (await renderExample('TopBar/TopBar', 'Standard', { env: { viewport, capsule } })).getByTestId('orders-topbar');
    assert.equal(bar.props[side], expected, side);
  }
  const none = (await renderExample('TopBar/TopBar', 'Standard', { env: { viewport, capsule: null } })).getByTestId('orders-topbar');
  assert.equal(none.props.paddingRight, 12, 'no capsule: only its own padding');
});

test('Glass floats each occupied region and keeps the gap clear', async () => {
  const screen = await renderExample('TopBar/TopBar', 'Floating');
  const root = screen.getByTestId('floating');
  assert.equal(root.props.glass, undefined);
  assert.equal(root.children.length, 2);
  for (const region of root.children) {
    assert.equal(region.children[0].props.glass, 'regular');
    assert.equal(region.children[0].props.scrollEdgeEffect, 'auto');
  }
});

test('Controls in a glass region are capsules, concentric with it; elsewhere they keep the control radius', async () => {
  const screen = await renderPage(`
    import { IconButton } from '@liulidesign/core/IconButton';
    import { SegmentedControl } from '@liulidesign/core/SegmentedControl';
    import { TopBar } from '@liulidesign/core/TopBar';
    export function render() { return <page>{[true, false].map(glass => <TopBar key={String(glass)} glass={glass}
      startContent={<IconButton icon="add" label="Add" onClick={() => {}} data-testid={'add-' + glass} />}
      centerContent={<SegmentedControl label="View" width="content" items={[{ value: 'a', label: 'A' }, { value: 'b', label: 'B' }]} value="a" onChange={() => {}} data-testid={'view-' + glass} />}
    />)}</page>; }
  `);
  for (const id of ['add', 'view']) {
    const [inside, plain] = [true, false].map(glass => screen.getByTestId(`${id}-${glass}`).props.radius);
    assert.ok(inside > 100, `${id} in glass: ${inside}`);
    assert.ok(plain <= 10, `${id} on a plain bar: ${plain}`);
  }
});

test('A button in a glass bar is ghost unless it names a variant; on a plain bar and in the actions of a glass dialog it keeps its own default', async () => {
  const screen = await renderPage(`
    import { Button } from '@liulidesign/core/Button';
    import { Dialog } from '@liulidesign/core/Dialog';
    import { ToggleButton } from '@liulidesign/core/ToggleButton';
    import { TopBar } from '@liulidesign/core/TopBar';
    export function render() { return <page>
      <TopBar glass heading="C" endContent={<ToggleButton label="Bold" value={false} onChange={() => {}} data-testid="toggle" />} />
      <TopBar glass heading="A" endContent={<><Button label="Edit" onClick={() => {}} data-testid="glass" /><Button variant="primary" label="Done" onClick={() => {}} data-testid="named" /></>} />
      <TopBar heading="B" endContent={<Button label="Edit" onClick={() => {}} data-testid="plain" />} />
      <Button variant="ghost" label="Ghost" onClick={() => {}} data-testid="ghost" /><Button label="Own" onClick={() => {}} data-testid="own" />
      <Dialog glass open onOpenChange={() => {}} label="Export" actions={<Button label="Later" onClick={() => {}} data-testid="action" />} />
    </page>; }
  `);
  const ground = id => screen.getByTestId(id).props.background;
  assert.equal(ground('glass'), ground('ghost'));
  assert.notEqual(ground('toggle'), 'surface');
  assert.equal(ground('named'), 'accent-solid');
  for (const id of ['plain', 'action']) assert.equal(ground(id), ground('own'), id);
  assert.notEqual(ground('own'), ground('ghost'));
});
