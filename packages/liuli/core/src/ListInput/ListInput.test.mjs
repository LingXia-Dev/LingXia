import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample, renderPage } from '../testing/harness.mjs';
// Wire props arrive decoded, built in the page's realm; this copies them into the test's.
const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));

const button = (screen, id) => screen.getByTestId(id);

test('Phones: the rows are a list named by the field; each remove button names its row', async () => {
  const screen = await renderExample('ListInput/ListInput', 'Phones');
  const list = screen.getByTestId('phones');
  assert.deepEqual([list.props.role, list.props.ariaLabel, list.children.length], ['list', 'Phone numbers', 2]);
  assert.equal(button(screen, 'phones-remove-p2').props.ariaLabel, 'Remove phone 2');
  assert.equal(screen.getByTestId('phone-1').props.ariaLabel, 'Phone 1');
});

test('Phones: add stops at max, remove stops at min, and the row that stays keeps its text', async () => {
  const screen = await renderExample('ListInput/ListInput', 'Phones');
  screen.press(button(screen, 'phones-add'));
  screen.press(button(screen, 'phones-add'));
  assert.equal(screen.getByTestId('phones').children.length, 4);
  assert.equal(button(screen, 'phones-add').props.onClick, undefined, 'four is the most');
  for (const key of ['p2', 'p3', 'p4']) screen.press(button(screen, `phones-remove-${key}`));
  assert.equal(screen.getByTestId('phones').children.length, 1);
  assert.equal(button(screen, 'phones-remove-p1').props.onClick, undefined, 'one row always stays');
  assert.equal(JSON.stringify(screen.getByTestId('phone-1').props).includes('912 345 678'), true, 'the first row kept what was typed');
});

test('Links: with no rows there is no list, only the add button and the error', async () => {
  const screen = await renderExample('ListInput/ListInput', 'Links');
  assert.equal(screen.queryAll(node => node.props.role === 'list').length, 0);
  screen.getByText('Add at least one link.');
  screen.press(button(screen, 'links-add'));
  assert.equal(screen.getByTestId('links').children.length, 1);
});

test('At large text: a row of controls wraps, the kind at a least width and the number under it', async () => {
  const screen = await renderExample('ListInput/ListInput', 'Phones');
  const row = screen.queryAll(node => node.props.flexWrap === 'wrap')[0];
  assert.ok(row, 'the row wraps');
  const kind = row.children[0];
  assert.deepEqual([kind.props.minWidth, kind.props.width], [112, undefined], 'the kind grows with its words from 112 pt');
  assert.equal(row.children[1].props.flexBasis, 128, 'the number wraps under it below 128 pt');
});

test('with no rows the field still carries its test id and data-* props', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(`
    import { ListInput } from '@liulidesign/core/ListInput';
    export function render() { return <page><ListInput label="Guests" rowKeys={[]} renderRow={() => null} onAdd={() => {}} onRemove={() => {}} data-testid="guests" data-field="guests" /></page>; }`);
  assert.deepEqual(wire(screen.getByTestId('guests').props.dataAttributes), { field: 'guests' });
  assert.equal(screen.getByTestId('guests-add').tag, 'button');
});

test('LineItems: a heading row built as each row is, so every heading sits over its column; unread', async () => {
  const screen = await renderExample('ListInput/ListInput', 'LineItems');
  const list = screen.getByTestId('lines');
  const headings = list.children[0];
  assert.equal(headings.props.ariaHidden, 1);
  const [row] = screen.queryAll(node => node.props.role === 'listitem');
  // The harness has no flex layout, so it compares what decides one: the same boxes, shares and gaps in both.
  const box = node => {
    const { grow, shrink, flexBasis, minWidth, gap, columnGap, flexDirection, paddingLeft, paddingRight, paddingInlineStart, paddingInlineEnd, width, widthPercent } = node.props;
    return JSON.stringify({ grow, shrink, flexBasis, minWidth, gap, columnGap, flexDirection, paddingLeft, paddingRight, paddingInlineStart, paddingInlineEnd, width, widthPercent });
  };
  const [headingCells, rowCells] = [headings.children[0], row.children[0]];
  assert.equal(box(headings.children[0]), box(row.children[0]), 'the headings take the row\'s width for the fields');
  assert.equal(box(headings), box(row), 'the same gap before the end');
  assert.deepEqual(headingCells.children.map(box), rowCells.children.map(box), 'each heading cell the same share as its field');
  assert.deepEqual(rowCells.children.map(cell => cell.props.grow), [3, 1, 1.5]);
  assert.equal(headings.children[1].props.inert, 1, 'its space is unseen and out of reach');
  assert.deepEqual([headings.children[1].props.height, headings.children[1].props.overflow], [0, 'hidden'], 'its width only: the headings keep the height of their text');
  assert.equal(headings.props.marginBottom, undefined, 'the list\'s gap below them');
  assert.equal(box(headings.children[1].children[0]), box(row.children[1]), 'a space the remove button\'s own size');
  assert.deepEqual(headingCells.children.map(cell => textOf(cell)), ['Item', 'Qty', 'Price']);
  screen.press(screen.getByTestId('lines-add'));
  assert.equal(screen.queryAll(node => node.props.role === 'listitem').length, 3);
});

test('with columns, a row that is not one control per column is refused', async () => {
  await assert.rejects(renderPage(`
    import { ListInput } from '@liulidesign/core/ListInput';
    export function render() { return <page><ListInput label="Rows" columns={[{ label: 'A' }, { label: 'B' }]} rowKeys={['r']} renderRow={() => <view />} onAdd={() => {}} onRemove={() => {}} /></page>; }`), /one control per column/);
});

test('Ordered: a grip ends each row, a drop moves the row with what was typed, and the move is announced', async () => {
  const screen = await renderExample('ListInput/ListInput', 'Ordered');
  const grip = screen.getByTestId('stops-grip-s1');
  assert.deepEqual([grip.props.reorderHandle, grip.props.ariaLabel], [1, 'Move stop 1']);
  const [rows] = screen.queryAll(node => node.props.onReorder !== undefined);
  assert.equal(rows.children.length, 3, 'only the rows move');
  screen.reorder(rows, 0, 2);
  const places = screen.queryAll(node => node.props.role === 'listitem').map(row => row.children.at(-1).testId);
  assert.deepEqual(places, ['stops-grip-s2', 'stops-grip-s3', 'stops-grip-s1']);
  assert.ok(JSON.stringify(screen.getByTestId('stop-s1').props).includes('Depot'), 'the moved row keeps its text');
  // The fields' own status regions are views.
  const [status] = screen.queryAll(node => node.tag === 'text' && node.props.role === 'status');
  assert.equal(textOf(status), 'Moved to place 3 of 3');
});

test('a ListInput without onReorder has no grips', async () => {
  const screen = await renderExample('ListInput/ListInput', 'Phones');
  assert.equal(screen.queryAll(node => node.props.reorderHandle).length, 0);
  assert.equal(screen.getByTestId('phones').children.length, 2);
});

test('Phones: once a removed row is gone, focus goes to the next row\'s remove button, else the previous one\'s, else Add once the rows left cannot be removed', async () => {
  const screen = await renderExample('ListInput/ListInput', 'Phones');
  screen.press(button(screen, 'phones-add'));
  screen.press(button(screen, 'phones-add'));
  const root = () => button(screen, 'phones-add').parent.parent;
  const requests = id => button(screen, id).props.focusRequest ?? 0;
  let height = 400;
  // The field's layout after the row went is when focus moves.
  const focuses = (id, act) => { const before = requests(id); act(); screen.layout(root(), { width: 320, height: height -= 50 }); return requests(id) > before; };
  assert.ok(focuses('phones-remove-p3', () => screen.press(button(screen, 'phones-remove-p2'))), 'the next row');
  assert.ok(focuses('phones-remove-p3', () => screen.press(button(screen, 'phones-remove-p4'))), 'the last row: the previous one');
  assert.ok(focuses('phones-add', () => screen.press(button(screen, 'phones-remove-p3'))), 'the one row left stays, so Add');
});

test('a removal the app declines, or holds for a confirm, leaves focus where it is', async () => {
  const screen = await renderPage(`
    import { ListInput } from '@liulidesign/core/ListInput';
    export function render() {
      return <page><ListInput label="Links" rowKeys={['a', 'b']} renderRow={index => <text>{'Row ' + index}</text>} onAdd={() => {}} onRemove={() => {}} data-testid="links" /></page>;
    }
  `);
  const requests = () => ['links-remove-b', 'links-add'].map(id => screen.getByTestId(id).props.focusRequest ?? 0);
  const before = requests();
  screen.press(screen.getByTestId('links-remove-a'));
  screen.layout(screen.getByTestId('links-add').parent.parent, { width: 320, height: 200 });
  assert.deepEqual(requests(), before);
});
