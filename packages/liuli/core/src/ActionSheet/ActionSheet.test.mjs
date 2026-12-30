import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample, renderPage } from '../testing/harness.mjs';
// Wire props arrive decoded, built in the page's realm; this copies them into the test's.
const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));

const sheet = (screen, testId) => screen.queryAll(node => node.testId === testId)[0];
const phone = { env: { sizeClass: 'compact', viewport: { width: 393, height: 852 } } };
const wide = { env: { sizeClass: 'regular', viewport: { width: 1024, height: 768 } } };

test('Basic on a phone: a named dialog on the bottom edge that drags off; a row closes it and runs its action', async () => {
  const screen = await renderExample('ActionSheet/ActionSheet', 'Basic', phone);
  assert.equal(sheet(screen, 'photo'), undefined);
  screen.press(screen.getByTestId('photo-open'));
  const panel = sheet(screen, 'photo');
  assert.equal(panel.props.ariaLabel, 'This photo');
  assert.deepEqual(wire(panel.props.drag), { axis: 'y', points: [0, '115%'], index: 0 }, 'off screen means past the gap under it too');
  screen.press(screen.getByTestId('photo-duplicate'));
  assert.equal(sheet(screen, 'photo'), undefined);
  assert.equal(textOf(screen.getByTestId('photo-done')), 'Duplicated');
});

test('the sheet floats 8 clear of the edges with its rows over the home indicator', async () => {
  const edges = { top: 0, right: 0, bottom: 34, left: 0 };
  const screen = await renderPage(`
    import { ActionSheet } from '@liulidesign/core/ActionSheet';
    export function render() { return <page><ActionSheet open onOpenChange={() => {}} label="Photo" items={[{ label: 'Share', onClick() {} }]} data-testid="s" /></page>; }
  `, { env: { sizeClass: 'compact', viewport: { width: 393, height: 852 }, insets: edges, safeArea: edges } });
  const inset = screen.getByTestId('s').props;
  assert.deepEqual([inset.width, inset.marginBottom, inset.paddingBottom], [377, 8 - 34, 12 + 34 - 8]);
  assert.deepEqual(wire(inset.drag).points, [0, '115%']);
});

test('Basic on a wide window: a panel in the middle that does not drag', async () => {
  const screen = await renderExample('ActionSheet/ActionSheet', 'Basic', wide);
  screen.press(screen.getByTestId('photo-open'));
  assert.equal(sheet(screen, 'photo').props.drag, undefined);
});

test('Basic: Cancel, Escape and a drag off all close it without running anything', async () => {
  const screen = await renderExample('ActionSheet/ActionSheet', 'Basic', phone);
  screen.press(screen.getByTestId('photo-open'));
  screen.press(screen.getByTestId('photo-cancel'));
  assert.equal(sheet(screen, 'photo'), undefined);
  screen.press(screen.getByTestId('photo-open'));
  assert.equal(screen.escape(), true);
  assert.equal(sheet(screen, 'photo'), undefined);
  screen.press(screen.getByTestId('photo-open'));
  screen.drag(sheet(screen, 'photo'), { phase: 'settle', index: 1, hidden: true });
  assert.equal(sheet(screen, 'photo'), undefined);
  assert.equal(textOf(screen.getByTestId('photo-done')), 'Nothing yet');
});

test('Basic: the destructive row is in the danger color, the others in the text color', async () => {
  const screen = await renderExample('ActionSheet/ActionSheet', 'Basic', phone);
  screen.press(screen.getByTestId('photo-open'));
  assert.equal(screen.getByTestId('photo-delete').props.color, 'danger');
  assert.equal(screen.getByTestId('photo-share').props.color, 'text');
  assert.equal(screen.getByTestId('photo-cancel').props.color, 'text');
});

test('WithMessage: the message is the dialog\'s description; Untitled keeps its title as its name only', async () => {
  const screen = await renderExample('ActionSheet/ActionSheet', 'WithMessage', phone);
  screen.press(screen.getByTestId('draft-open'));
  const panel = sheet(screen, 'draft');
  const described = screen.queryAll(node => node.props.elementId !== undefined && node.props.elementId === panel.props.ariaDescribedBy);
  assert.equal(textOf(described[0]), 'Unsaved changes are lost if you discard it.');
  const untitled = await renderExample('ActionSheet/ActionSheet', 'Untitled', phone);
  untitled.press(untitled.getByTestId('order-open'));
  assert.equal(sheet(untitled, 'order').props.ariaLabel, 'Order');
  assert.equal(untitled.queryAll(node => node.props.role === 'heading').length, 0);
});

test('the sheet is glass whatever its rows and message', async () => {
  for (const [example, id] of [['Basic', 'photo'], ['WithMessage', 'draft']]) {
    const screen = await renderExample('ActionSheet/ActionSheet', example, phone);
    screen.press(screen.getByTestId(`${id}-open`));
    assert.equal(sheet(screen, id).props.glass, 'regular', example);
  }
});
