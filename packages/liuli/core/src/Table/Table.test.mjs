import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { runInContext } from 'node:vm';
import { renderExample, renderPage } from '../testing/harness.mjs';
// A wire prop as text, to match against: a structured one is its JSON.
const text = value => typeof value === 'string' ? value : JSON.stringify(value);

const rows = screen => screen.queryAll(node => node.props.role === 'row');

test('Invoices: a grid named by its label; every row is a grid of the same tracks, so the columns line up', async () => {
  const screen = await renderExample('Table/Table', 'Invoices');
  const table = screen.getByTestId('invoices');
  assert.equal(table.props.role, 'grid');
  assert.equal(table.props.ariaLabel, 'Invoices');
  const [header, body] = table.children;
  assert.equal(header.props.ariaHidden, 1, 'each cell is read with its heading');
  assert.deepEqual(header.children.map(textOf), ['Customer', 'Due', 'Amount']);
  assert.equal(rows(screen).length, 4);
  assert.deepEqual(rows(screen).map(row => row.parent), Array(4).fill(body));
  const templates = [header, ...rows(screen)].map(row => row.props.gridTemplateColumns);
  assert.ok(templates[0], 'the header carries a template');
  assert.equal(new Set(templates).size, 1);
  assert.equal(rows(screen)[0].props.minHeight, 44);
});

test('Invoices: a cell is read with its heading and its formatted value; numbers sit at the end edge in tabular figures', async () => {
  const screen = await renderExample('Table/Table', 'Invoices');
  const cells = screen.getByTestId('invoices-INV-1043').children;
  assert.deepEqual(cells.map(cell => [cell.props.role, cell.props.ariaLabel]), [['gridcell', 'Customer: Blue Harbor'], ['gridcell', 'Due: 9 Nov'], ['gridcell', 'Amount: $420.50']]);
  assert.ok(cells.every(cell => cell.children[0].props.ariaHidden === 1), 'the text is not read a second time');
  const amount = cells[2].children[0];
  assert.deepEqual([amount.text, cells[2].props.textAlign, amount.props.fontVariantNumeric, amount.props.whiteSpace], ['$420.50', 'end', 'tabular-nums', 'nowrap']);
  const heading = screen.getByTestId('invoices').children[0].children[2];
  assert.equal(heading.props.textAlign, 'end', 'the heading sits over its numbers');
});

test('Pressable: each row is one button read as its cells in order; pressing one selects it', async () => {
  const screen = await renderExample('Table/Table', 'Pressable');
  const row = id => screen.getByTestId(`pressable-${id}`);
  assert.deepEqual([row('INV-1044').tag, row('INV-1044').props.role], ['button', 'gridcell'], 'a grid\'s row holds a cell, the whole row wide');
  assert.equal(row('INV-1044').parent.props.role, 'row');
  assert.equal(row('INV-1044').props.ariaLabel, 'Customer: Kestrel & Co, Status: Overdue, Amount: $96.00');
  assert.ok(row('INV-1044').children.every(cell => cell.props.role === undefined), 'the cells are drawn only');
  assert.deepEqual([row('INV-1043').props.ariaSelected, row('INV-1044').props.ariaSelected], [1, 0]);
  screen.press(row('INV-1044'));
  assert.deepEqual([row('INV-1043').props.ariaSelected, row('INV-1044').props.ariaSelected], [0, 1]);
  assert.equal(row('INV-1044').props.background, 'accent-soft');
});

test('Scrolling: the rows scroll under a heading that stays outside the scroll; compact rows are 36 px', async () => {
  const screen = await renderExample('Table/Table', 'Scrolling');
  const [header, body] = screen.getByTestId('cities').children;
  assert.equal(body.tag, 'list', 'a capped body builds only the rows near the screen');
  assert.equal(body.props.maxHeight, 216);
  assert.equal(header.props.position, undefined, 'nothing sticky is needed');
  assert.ok(rows(screen).length >= 1, 'the rows near the screen are built');
  assert.equal(rows(screen)[0].props.minHeight, 36);
  assert.match(text(header.props.gridTemplateColumns), /72px$/, 'a width in px is a fixed track');
});

test('StateEmpty: the headings stay and the empty line, with its hint under it, stands in for the rows', async () => {
  const screen = await renderExample('Table/Table', 'StateEmpty');
  assert.equal(rows(screen).length, 0);
  const [header, empty, measure] = screen.getByTestId('empty').children;
  assert.deepEqual(empty.children.map(textOf), ['No invoices yet', 'Invoices you send appear here.']);
  assert.deepEqual([textOf(header), measure.props.width, measure.props.height, measure.props.opacity], ['CustomerDueAmount', 0, 0, undefined]);
});

test('StateFailed: the error stands in for the rows and is announced; the retry button tries again', async () => {
  const screen = await renderExample('Table/Table', 'StateFailed');
  assert.equal(rows(screen).length, 0);
  const alert = screen.queryAll(node => node.props.role === 'alert');
  assert.deepEqual(alert.map(textOf), ['The invoices could not load.']);
  const retry = screen.getByTestId('failed-retry');
  assert.equal(retry.props.ariaLabel ?? textOf(retry), 'Try again');
  screen.press(retry);
  assert.ok(screen.getByTestId('failed'), 'the table stays, its error in place until the app clears it');
});

test('Members: where a text column is too narrow the records stack; measured wide, they are columns again', async () => {
  const screen = await renderExample('Table/Table', 'Members');
  const table = () => screen.getByTestId('members');
  // 326 - 32 padding - 36 gaps - 148 fixed leaves 110 pt for 3.5 shares: Role would get 47 pt.
  screen.layout(table(), { width: 326, height: 300 });
  assert.equal(table().children.some(child => textOf(child) === 'NameRoleJoinedHours'), false, 'no heading row');
  const block = screen.getByTestId('members-Ben Okafor');
  assert.equal(block.props.role, 'row');
  assert.equal(block.props.gridTemplateColumns, undefined);
  const [first, pairs] = block.children;
  assert.deepEqual(first.children.map(cell => [cell.props.role, cell.props.ariaLabel]), [['gridcell', 'Name: Ben Okafor'], ['gridcell', 'Hours: 918.0']]);
  const [name, hours] = first.children.map(cell => cell.children[0]);
  assert.deepEqual([name.props.fontWeight, first.children[1].props.textAlign, hours.props.fontVariantNumeric], [500, 'end', 'tabular-nums'], 'the name leads; the number keeps the end edge and its figures');
  assert.equal(first.children[1].props.shrink, 0, 'the number is never squeezed');
  assert.deepEqual(pairs.children.map(pair => [pair.props.ariaLabel, pair.children.map(part => part.text).join(' ')]), [['Role: Designer', 'Role Designer'], ['Joined: 3 Mar 2023', 'Joined 3 Mar 2023']]);
  assert.deepEqual(pairs.children[0].children.map(part => [part.props.color, part.props.fontSize]), [['text-muted', 13], ['text', 13]]);
  assert.equal(pairs.props.flexWrap, 'wrap', 'a pair moves to the next line whole');

  screen.layout(table(), { width: 700, height: 300 });
  assert.equal(textOf(table().children[0]), 'NameRoleJoinedHours', 'the headings are back');
  assert.ok(screen.getByTestId('members-Ben Okafor').props.gridTemplateColumns);
});

test('layout: columns holds whatever the width; a short text column does not stack a three-column table on a phone', async () => {
  const held = await renderExample('Table/Table', 'MembersColumns');
  held.layout(held.getByTestId('members-columns'), { width: 326, height: 300 });
  assert.ok(held.getByTestId('members-columns-Ben Okafor').props.gridTemplateColumns);
  const three = await renderExample('Table/Table', 'Invoices');
  three.layout(three.getByTestId('invoices'), { width: 326, height: 300 });
  assert.ok(three.getByTestId('invoices-INV-1043').props.gridTemplateColumns, 'Due gets 68 pt and its longest value, "20 Nov", needs about 48');
});

test('At large text: measured wider type stacks the records; a number is never cut and a heading never ends in an ellipsis', async () => {
  const screen = await renderExample('Table/Table', 'Invoices');
  const table = () => screen.getByTestId('invoices');
  const isColumns = () => Boolean(screen.getByTestId('invoices-INV-1043').props.gridTemplateColumns);
  // The measure line is last and unseen: the alphabet in body type, then each number column's widest value.
  const measured = () => table().children.at(-1).children;
  const [alphabet, amount] = measured();
  assert.deepEqual([alphabet.text, amount.text, amount.props.whiteSpace, amount.props.fontVariantNumeric], ['abcdefghijklmnopqrstuvwxyz', '$1,280.00', 'nowrap', 'tabular-nums']);
  const set = (charWidth, amountWidth) => {
    screen.layout(measured()[0], { width: charWidth * 26, height: 22 });
    screen.layout(measured()[1], { width: amountWidth, height: 22 });
  };
  // 326 - 32 padding - 24 gaps leaves 67.5 pt a share: Customer 135, Amount 67.5.
  screen.layout(table(), { width: 326, height: 300 });
  set(8, 64);
  assert.ok(isColumns(), 'at the standard size every column holds its values');
  set(8, 84);
  assert.equal(isColumns(), false, 'a number wider than its column stacks the table rather than run past its edge');
  set(16, 64);
  assert.equal(isColumns(), false, 'at twice the size Customer is under 11 characters: stacked, not broken mid-word');
  const columns = await renderExample('Table/Table', 'MembersColumns');
  const headings = columns.getByTestId('members-columns').children[0].children;
  assert.ok(headings.every(heading => heading.props.numberOfLines === undefined && heading.props.textOverflow === undefined), 'a heading wraps; it is never cut');
});

const order = (screen, id) => rows(screen).map(row => row.testId ?? row.children[0]?.testId).map(key => key.slice(id.length + 1));

test('Sortable: a heading is a column header button named by its column, its order in aria-sort; a press sorts ascending, a second descending; the row without an amount stays last', async () => {
  const screen = await renderExample('Table/Table', 'Sortable');
  const heading = field => screen.getByTestId(`sortable-sort-${field}`);
  // The order is the header's state, said by the reader; the name stays the column's.
  const read = field => [heading(field).props.role, heading(field).props.ariaLabel, heading(field).props.ariaSort];
  const header = screen.getByTestId('sortable').children[0];
  assert.notEqual(header.props.ariaHidden, 1, 'the headings that sort are reached');
  assert.equal(heading('amount').tag, 'button');
  assert.deepEqual(read('amount'), ['columnheader', 'Amount', undefined]);
  assert.deepEqual(order(screen, 'sortable'), ['INV-1042', 'INV-1043', 'INV-1044', 'INV-1045', 'INV-1046'], 'as given until a heading is pressed');
  screen.press(heading('amount'));
  assert.deepEqual(read('amount'), ['columnheader', 'Amount', 'ascending']);
  assert.deepEqual(order(screen, 'sortable'), ['INV-1044', 'INV-1043', 'INV-1042', 'INV-1045', 'INV-1046']);
  screen.press(heading('amount'));
  assert.deepEqual(read('amount'), ['columnheader', 'Amount', 'descending']);
  assert.deepEqual(order(screen, 'sortable'), ['INV-1045', 'INV-1042', 'INV-1043', 'INV-1044', 'INV-1046'], 'empty last both ways');
  screen.press(heading('customer'));
  assert.deepEqual([read('amount'), read('customer')], [['columnheader', 'Amount', undefined], ['columnheader', 'Customer', 'ascending']], 'one column orders the rows');
  assert.deepEqual(order(screen, 'sortable'), ['INV-1046', 'INV-1043', 'INV-1044', 'INV-1045', 'INV-1042']);
  screen.press(heading('customer'));
  screen.press(heading('customer'));
  assert.deepEqual(read('customer'), ['columnheader', 'Customer', undefined], 'a third press goes back to the rows as given');
  assert.deepEqual(order(screen, 'sortable'), ['INV-1042', 'INV-1043', 'INV-1044', 'INV-1045', 'INV-1046']);
});

test('SortControlled: the page holds the order; the table sorts by it and asks for the next', async () => {
  const screen = await renderExample('Table/Table', 'SortControlled');
  assert.deepEqual(order(screen, 'sort-controlled'), ['INV-1045', 'INV-1046', 'INV-1043', 'INV-1042', 'INV-1044'], 'latest due first');
  assert.deepEqual([screen.getByTestId('sort-controlled-sort-dueOn').props.ariaLabel, screen.getByTestId('sort-controlled-sort-dueOn').props.ariaSort], ['Due', 'descending']);
  screen.press(screen.getByTestId('sort-controlled-sort-dueOn'));
  assert.deepEqual(order(screen, 'sort-controlled'), ['INV-1042', 'INV-1043', 'INV-1044', 'INV-1045', 'INV-1046'], 'after descending, the rows as given');
  screen.press(screen.getByTestId('sort-controlled-sort-dueOn'));
  assert.deepEqual(order(screen, 'sort-controlled'), ['INV-1044', 'INV-1042', 'INV-1043', 'INV-1046', 'INV-1045']);
});

test('defaultSort starts the headings\' order; presorted shows the order and keeps the rows as given', async () => {
  const page = props => `
    import { Table } from '@liulidesign/core/Table';
    const rows = [{ id: 'b', n: 2 }, { id: 'a', n: 1 }, { id: 'c', n: 3 }];
    export function render() {
      return <page><Table label="T" data-testid="t" layout="columns" keyField="id" rows={rows} columns={[{ field: 'n', header: 'N', sortable: true }]} ${props} /></page>;
    }`;
  const own = await renderPage(page(`defaultSort={{ field: 'n', direction: 'descending' }}`));
  assert.deepEqual(order(own, 't'), ['c', 'b', 'a']);
  assert.equal(own.getByTestId('t-sort-n').props.ariaSort, 'descending');
  const server = await renderPage(page(`sort={{ field: 'n', direction: 'ascending' }} presorted`));
  assert.deepEqual(order(server, 't'), ['b', 'a', 'c'], 'the server\'s order, untouched');
  assert.equal(server.getByTestId('t-sort-n').props.ariaSort, 'ascending');
});

test('text sorts as the language does: case aside and numbers inside it by value; a column compare wins', async () => {
  const screen = await renderPage(`
    import { Table } from '@liulidesign/core/Table';
    const rows = [{ name: 'item 10', rank: 'b' }, { name: 'Item 9', rank: 'c' }, { name: 'apple', rank: 'a' }];
    export function render() {
      return <page><Table label="Things" data-testid="t" layout="columns" columns={[
        { field: 'name', header: 'Name', sortable: true },
        { field: 'rank', header: 'Rank', sortable: true, compare: (a, b) => (a.rank < b.rank ? 1 : a.rank > b.rank ? -1 : 0) },
      ]} rows={rows} keyField="name" /></page>;
    }
  `);
  screen.press(screen.getByTestId('t-sort-name'));
  assert.deepEqual(order(screen, 't'), ['apple', 'Item 9', 'item 10']);
  screen.press(screen.getByTestId('t-sort-rank'));
  assert.deepEqual(order(screen, 't'), ['Item 9', 'item 10', 'apple'], 'compare reversed: c, b, a ascending');
});

test('SortStacked: a menu above the records picks the column; the button beside it turns the order round', async () => {
  const screen = await renderExample('Table/Table', 'SortStacked');
  const trigger = () => screen.getByTestId('sort-stacked-sort');
  assert.equal(trigger().parent.props.ariaLabel, 'Sort', 'a group named Sort');
  assert.equal(trigger().props.ariaLabel, 'Sort');
  assert.equal(screen.queryAll(node => node.testId === 'sort-stacked-direction').length, 0, 'no order before a column');
  screen.press(trigger());
  screen.press(screen.queryAll(node => node.props.role === 'menuitemradio' && node.props.ariaLabel === 'Amount')[0]);
  assert.equal(trigger().props.ariaLabel, 'Amount');
  assert.equal(screen.getByTestId('sort-stacked-direction').props.ariaLabel, 'Sort descending');
  screen.press(screen.getByTestId('sort-stacked-direction'));
  assert.equal(screen.getByTestId('sort-stacked-direction').props.ariaLabel, 'Sort ascending');
  assert.deepEqual(order(screen, 'sort-stacked'), ['INV-1045', 'INV-1042', 'INV-1043', 'INV-1044', 'INV-1046']);
});

test('Selectable: a checkbox on each row, named by its first field, and one for all that is mixed while some are checked', async () => {
  const screen = await renderExample('Table/Table', 'Selectable');
  const box = id => screen.getByTestId(id);
  const status = () => textOf(screen.queryAll(node => node.props.role === 'status')[0]);
  assert.equal(box('selectable-INV-1044-select').props.ariaLabel, 'Select Kestrel & Co');
  assert.equal(box('selectable-select-all').props.ariaLabel, 'Select all rows');
  assert.equal(box('selectable-select-all').props.mixed, 1);
  assert.equal(status(), '1 selected');
  screen.toggle(box('selectable-INV-1042-select'), true);
  assert.equal(status(), '2 selected');
  assert.equal(box('selectable-INV-1042-select').props.checked, 1);
  screen.toggle(box('selectable-select-all'), true);
  assert.equal(status(), '5 selected');
  assert.equal(box('selectable-select-all').props.checked, 1);
  assert.equal(box('selectable-select-all').props.mixed, undefined);
  screen.toggle(box('selectable-select-all'), false);
  assert.equal(status(), 'None selected');
});

test('SelectableStacked: the checkbox for all leads the bar, beside the sort menu', async () => {
  const screen = await renderExample('Table/Table', 'SelectableStacked');
  const all = () => screen.getByTestId('selectable-stacked-select-all');
  assert.ok(screen.getByTestId('selectable-stacked-sort'));
  assert.equal(all().props.checked, 0);
  screen.toggle(screen.getByTestId('selectable-stacked-INV-1045-select'), true);
  assert.equal(all().props.mixed, 1);
});

test('Stacked: the name and its figure share a wrapping line; the name keeps whole words, so its longest one wraps the figure under it', async () => {
  for (const textScale of [1, 2]) {
    const screen = await renderExample('Table/Table', 'SortStacked', { env: { textScale } });
    const lead = screen.getByTestId('sort-stacked-INV-1044').children[0];
    assert.deepEqual([lead.props.flexDirection, lead.props.flexWrap], ['row', 'wrap'], `at text scale ${textScale}`);
    assert.deepEqual(lead.children.map(textOf), ['Kestrel & Co', '$96.00']);
    const [name] = lead.children;
    assert.deepEqual([name.props.grow, name.props.minWidth], [1, undefined], 'no zero minimum: the longest word holds the line');
    assert.equal(name.children[0].props.overflowWrap, 'break-word', 'not anywhere, which would let the name shrink to a letter');
  }
});

test('Loading: the grid is busy, placeholder rows say what loads, and the empty label waits', async () => {
  const screen = await renderExample('Table/Table', 'Loading');
  const grid = screen.getByTestId('loading');
  assert.equal(grid.props.ariaBusy, 1);
  const status = screen.queryAll(node => node.props.role === 'status' && node.props.ariaLabel === 'Loading Invoices')[0];
  assert.ok(status);
  assert.equal(status.children.length, 4);
  assert.ok(!JSON.stringify(grid).includes('No invoices yet'));
});

test('LoadingStacked: the checkbox for all is off while the rows load', async () => {
  const screen = await renderExample('Table/Table', 'LoadingStacked');
  assert.equal(screen.getByTestId('loading-stacked-select-all').props.enabled, 0);
});

test('LoadingStacked at accessibility text sizes: the figure bar goes under the name bar, as the loaded figure does', async () => {
  const lead = screen => screen.queryAll(node => node.props.ariaLabel === 'Loading Invoices')[0].children[0].children[1].children[0];
  const large = lead(await renderExample('Table/Table', 'LoadingStacked', { env: { textScale: 2 } }));
  assert.notEqual(large.props.flexDirection, 'row');
  assert.equal(large.children.length, 2);
  const small = lead(await renderExample('Table/Table', 'LoadingStacked'));
  assert.equal(small.props.flexDirection, 'row');
});

test('a number column named past the 64 characters a box name holds still measures its figures', async () => {
  const field = `amount_${'x'.repeat(70)}`;
  const screen = await renderPage(`
    import { Table } from '@liulidesign/core/Table';
    const rows = [{ id: 'a', ${field}: 1200 }, { id: 'b', ${field}: 7 }];
    export function render() {
      return <page><Table label="Totals" data-testid="t" layout="columns" columns={[
        { field: 'id', header: 'Id' },
        { field: '${field}', header: 'Amount', align: 'end' },
      ]} rows={rows} keyField="id" /></page>;
    }
  `);
  assert.equal(order(screen, 't').length, 2);
});

test('Long: two thousand rows under a cap build only those near the screen', async () => {
  const screen = await renderExample('Table/Table', 'Long');
  const built = rows(screen);
  assert.ok(built.length > 0 && built.length < 100, `${built.length} rows built`);
  assert.equal(screen.getByTestId('orders').children[1].tag, 'list');
});

// The width of the slot the button sits in: its nearest ancestor that has one.
const slotWidth = node => { let at = node.parent; while (at && at.props.width === undefined) at = at.parent; return at?.props.width; };
const statusText = screen => screen.queryAll(node => node.props.role === 'status').map(textOf).join('');

test('RowMenu: with a mouse each row still ends in a tighter button for its actions, and a secondary click on the row opens the same menu', async () => {
  const screen = await renderExample('Table/Table', 'RowMenu', { env: { pointer: 'fine' } });
  assert.equal(screen.queryAll(node => node.props.ariaLabel?.startsWith?.('Actions for')).length, 4, 'a keyboard and a screen reader reach each menu');
  assert.equal(slotWidth(screen.getByTestId('row-menu-INV-1042-more')), 36, 'its room is tighter with a mouse');
  screen.fire(screen.getByTestId('row-menu-INV-1043-menu'), 'onContextMenu', JSON.stringify({ pageX: 120, pageY: 200, pointer: 'mouse' }));
  await new Promise(resolve => setImmediate(resolve));
  const download = screen.queryAll(node => node.props.role === 'menuitem' && node.props.ariaLabel === 'Download PDF')[0];
  screen.press(download);
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(statusText(screen), 'Downloaded INV-1043');
});

test('RowMenu: on touch each row ends in a button named for its actions, the headings keep its room, and a row\'s own entries are its own', async () => {
  const screen = await renderExample('Table/Table', 'RowMenu', { env: { pointer: 'coarse', viewport: { width: 1024, height: 768 }, sizeClass: 'regular' } });
  const more = screen.getByTestId('row-menu-INV-1042-more');
  assert.equal(slotWidth(more), 44);
  assert.equal(more.props.ariaLabel, 'Actions for Northwind');
  screen.press(more);
  const remind = () => screen.queryAll(node => node.props.role === 'menuitem' && node.props.ariaLabel === 'Send reminder')[0];
  assert.equal(remind().props.enabled, 0, 'a paid invoice has no reminder to send');
  screen.press(screen.getByTestId('row-menu-INV-1044-more'));
  screen.press(remind());
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(statusText(screen), 'Reminded Kestrel & Co');
});

test('Totals: a summary line under the headings, in the heading\'s edge, each read with its column; stacked, a line of pairs', async () => {
  const wide = { env: { sizeClass: 'regular', viewport: { width: 1024, height: 768 } } };
  const screen = await renderExample('Table/Table', 'Totals', wide);
  const line = screen.queryAll(node => node.props.role === 'row' && node.props.ariaLabel === 'Summary')[0];
  const read = line.children.flatMap(function cellsOf(node) { return [...(node.props.role === 'gridcell' ? [node.props.ariaLabel] : []), ...(node.children ?? []).flatMap(cellsOf)]; });
  assert.deepEqual(read, ['Customer: 4 invoices', 'Amount: $4,946.50']);
  assert.equal(line.parent.props.borderBottomWidth, 1, 'the headings and the summary share one rule under them');
  const narrow = await renderPage(`
    import { Table } from '@liulidesign/core/Table';
    const rows = [{ id: 'a', name: 'Ana', team: 'Design', since: '2021', hours: 32 }, { id: 'b', name: 'Kai', team: 'Ops', since: '2019', hours: 40 }];
    export function render() {
      return <page><Table label="Members" layout="stacked" keyField="id" rows={rows} columns={[
        { field: 'name', header: 'Name' }, { field: 'team', header: 'Team' },
        { field: 'hours', header: 'Hours', align: 'end', summary: list => String(list.reduce((sum, row) => sum + row.hours, 0)) },
      ]} /></page>;
    }
  `);
  const stacked = narrow.queryAll(node => node.props.role === 'row' && node.props.ariaLabel === 'Summary')[0];
  assert.deepEqual(stacked.children.filter(Boolean).map(cell => cell.props.ariaLabel), ['Hours: 72']);
});

const listOf = screen => screen.queryAll(node => node.tag === 'list')[0];
// The set a load makes when it settles renders on the next frame, as the host renders pending state.
const settle = async screen => { for (let i = 0; i < 8; i++) await Promise.resolve(); screen.rerender(); };
// The list at its end, as the engine reports it on mount and again after a commit that changes its
// extent: a report for the end it is still at is a layout one.
const lastAt = new WeakMap();
const atEnd = async (screen, at = true) => {
  const reason = at && lastAt.get(screen) === true ? 'layout' : 'scroll';
  lastAt.set(screen, at);
  screen.fire(listOf(screen), 'scrollEdgeAction', JSON.stringify({ edge: 'end', at, reason }));
  await settle(screen);
};
// A loader the test holds: `loads` collects how to settle each call; the page counts the loads it aborted.
const loader = (hasMore = 'true') => `
  import { useLocal } from '@lingxia/view';
  import { Table } from '@liulidesign/core/Table';
  export function render({ actions }) {
    const count = useLocal(5), shown = useLocal(true), aborted = useLocal(0);
    const rows = Array.from({ length: count.value }, (_, i) => ({ id: 'r' + i, n: i }));
    const load = ({ signal }) => {
      signal.addEventListener('abort', () => aborted.set(n => n + 1));
      return actions.load({}, { signal }).then(n => count.set(latest => latest + n));
    };
    return <page>
      <button data-testid="hide" onClick={() => shown.set(false)}>Hide</button>
      <text data-testid="aborted">{String(aborted.value)}</text>
      {shown.value && <Table label="Rows" columns={[{ field: 'id', header: 'Id', sortable: true }, { field: 'n', header: 'N', align: 'end' }]} rows={rows} maxHeight={600}
        hasMore={${hasMore}} loadMoreAction={load} data-testid="t" />}
    </page>;
  }`;
// The page runs in its own context: each load reaches the test's list through an action it answers.
const start = async (hasMore) => {
  globalThis.loads = [];
  return renderPage(loader(hasMore), { actions: { load: () => new Promise((resolve, reject) => { loads.push({ add: resolve, fail: reject }); }) } });
};
const abortedOf = screen => Number(textOf(screen.getByTestId('aborted')));

test('LoadMore: reaching the end loads the next rows, until there are none', async () => {
  const screen = await renderExample('Table/Table', 'LoadMore');
  assert.equal(listOf(screen).props.listCount, 31, 'thirty rows and the end row');
  await atEnd(screen);
  assert.equal(listOf(screen).props.listCount, 61);
  await atEnd(screen);
  assert.equal(listOf(screen).props.listCount, 90, 'the last page: no end row');
  assert.throws(() => screen.getByTestId('activity-more'));
});

test('rows that do not fill the box keep loading: each commit that adds rows reports the end again, until the box fills', async () => {
  const screen = await start();
  await atEnd(screen);
  assert.equal(loads.length, 1, 'five rows fit, so the end is reached on mount');
  assert.equal(screen.getByTestId('t').props.ariaBusy, 1);
  loads[0].add(5);
  await atEnd(screen);
  assert.equal(loads.length, 2, 'the rows arrived and the list is still at its end');
  loads[1].add(5);
  await atEnd(screen, false);
  assert.equal(loads.length, 2, 'the box filled: the end is left, nothing more is asked');
  assert.equal(screen.getByTestId('t').props.ariaBusy, undefined);
  await atEnd(screen);
  assert.equal(loads.length, 3, 'scrolled to the end again');
});

test('rows that do not fill the box stop asking once hasMore goes false', async () => {
  const screen = await start('count.value < 10');
  await atEnd(screen);
  loads[0].add(5);
  await settle(screen);
  assert.equal(listOf(screen).props.listCount, 10, 'ten rows and no end row');
  await atEnd(screen);
  assert.equal(loads.length, 1, 'nothing left to ask for');
});

test('hasMore turning true again at the end asks once: the end row comes back and the end is reported again', async () => {
  globalThis.loads = [];
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { Table } from '@liulidesign/core/Table';
    export function render({ actions }) {
      const more = useLocal(false);
      const rows = Array.from({ length: 5 }, (_, i) => ({ id: 'r' + i, n: i }));
      return <page>
        <button data-testid="more" onClick={() => more.set(true)}>More</button>
        <Table label="Rows" columns={[{ field: 'id', header: 'Id' }, { field: 'n', header: 'N', align: 'end' }]} rows={rows} maxHeight={600}
          hasMore={more.value} loadMoreAction={({ signal }) => new Promise(() => { actions.track(undefined, { signal }); })} data-testid="t" />
      </page>;
    }`, { actions: { track: load => { loads.push(load); } } });
  await atEnd(screen);
  assert.equal(loads.length, 0, 'at the end with nothing more');
  screen.press(screen.getByTestId('more'));
  assert.equal(listOf(screen).props.listCount, 6, 'the end row is back');
  await atEnd(screen);
  assert.equal(loads.length, 1);
  await atEnd(screen);
  assert.equal(loads.length, 1, 'one load at a time');
});

test('a failed load waits for its retry, not a scroll; a new order clears it', async () => {
  const screen = await start();
  await atEnd(screen);
  loads[0].fail(Object.assign(Error('offline'), { name: 'LxError', code: 'E_NETWORK' }));
  await settle(screen);
  assert.equal(screen.getByTestId('t').props.ariaBusy, undefined, 'failed, no longer busy');
  await atEnd(screen);
  assert.equal(loads.length, 1, 'a failure is retried by its button, not by scrolling');
  screen.press(screen.getByTestId('t-sort-id'));
  await atEnd(screen);
  assert.equal(loads.length, 2, 'a new order clears the failure and asks again');
});

test('a new order aborts the load in flight, ignores its result and asks again', async () => {
  const screen = await start();
  await atEnd(screen);
  await atEnd(screen);
  assert.equal(loads.length, 1, 'one request at a time');
  screen.press(screen.getByTestId('t-sort-id'));
  assert.equal(abortedOf(screen), 1);
  assert.equal(screen.getByTestId('t').props.ariaBusy, undefined, 'the request in flight is dropped');
  loads[0].fail(Object.assign(Error('aborted'), { name: 'LxError', code: 'E_ABORT' }));
  await settle(screen);
  await atEnd(screen);
  assert.equal(loads.length, 2, 'an abort is not a failure: the new order asks again');
});

test('a loader that cancels itself is not a failure: no failure row, and the end asks again', async () => {
  const screen = await start();
  await atEnd(screen);
  loads[0].fail(Object.assign(Error('canceled'), { name: 'LxError', code: 'E_ABORT' }));
  await settle(screen);
  assert.equal(abortedOf(screen), 0);
  assert.equal(screen.getByTestId('t').props.ariaBusy, undefined);
  await atEnd(screen);
  assert.equal(loads.length, 2, 'idle again, not failed');
});

test('leaving the page aborts the load in flight, and its late result is ignored', async () => {
  const screen = await start();
  await atEnd(screen);
  screen.press(screen.getByTestId('hide'));
  await settle(screen);
  assert.equal(abortedOf(screen), 1, 'unmounting aborts it');
  loads[0].add(5);
  await settle(screen);
  assert.throws(() => screen.getByTestId('t'));
});

test('loadMoreAction={() => more.run()}: a failed run, resolved and not rejected, is a failure that waits for its retry', async () => {
  // `page` is served as a channel so it is a real catalog action; its calls wait in takeRequests.
  const screen = await renderPage(`
    import { useAction } from '@lingxia/view';
    import { Table } from '@liulidesign/core/Table';
    export function render({ actions }) {
      const more = useAction(actions.page);
      const rows = Array.from({ length: 5 }, (_, i) => ({ id: 'r' + i, n: i }));
      return <page><Table label="Rows" columns={[{ field: 'id', header: 'Id' }, { field: 'n', header: 'N', align: 'end' }]} rows={rows} maxHeight={600}
        hasMore loadMoreAction={() => more.run()} data-testid="t" /></page>;
    }`, { channels: { page() {} } });
  const fail = async () => {
    const calls = screen.takeRequests().filter(request => request.kind === 'req' && request.method === 'page');
    for (const { id } of calls) {
      screen.host.__lingxiaFrame = JSON.stringify({ v: 2, kind: 'res', id, ok: false, error: { code: 'E_NETWORK', message: 'offline' } });
      runInContext('__lingxiaReceiveActionResponse(JSON.parse(__lingxiaFrame))', screen.host);
    }
    await settle(screen);
    return calls.length;
  };
  await atEnd(screen);
  assert.equal(await fail(), 1);
  assert.equal(screen.getByTestId('t').props.ariaBusy, undefined, 'failed, no longer busy');
  await atEnd(screen);
  assert.equal(await fail(), 0, 'read as a failure, it waits for its retry: an idle table would ask again');
});

test('loadMoreAction without maxHeight fails to type-check; untyped, a warning points at Pagination once', async () => {
  const warned = [], warn = console.warn;
  console.warn = message => warned.push(String(message));
  try {
    await renderPage(`
      import { Table } from '@liulidesign/core/Table';
      export function render() { return <page><Table label="Rows" columns={[{ field: 'id', header: 'Id' }]} rows={[{ id: 'a' }]} hasMore loadMoreAction={() => Promise.resolve()} /></page>; }`);
    assert.equal(warned.filter(line => /needs maxHeight.*Pagination/.test(line)).length, 1);
  } finally {
    console.warn = warn;
  }
});

test('rowMenu: a closed row menu costs its row a few components; opening one rebuilds only that row and the panel', async () => {
  const screen = await renderPage(`
    import { Table } from '@liulidesign/core/Table';
    export function render() {
      const rows = Array.from({ length: 50 }, (_, i) => ({ id: 'r' + i, name: 'Row ' + i, n: i }));
      return <page><Table keyField="name" label="Rows" columns={[{ field: 'name', header: 'Name' }, { field: 'n', header: 'N', align: 'end' }]} rows={rows}
        rowMenu={row => [{ label: 'Open', onClick: () => {} }, { label: 'Rename', onClick: () => {} }, { type: 'divider' }, { label: 'Delete', variant: 'destructive', onClick: () => {} }]}
        data-testid="t" /></page>;
    }`, { env: { pointer: 'coarse', viewport: { width: 1024, height: 768 }, sizeClass: 'regular' } });
  // Per row: the row, its context menu and "…" menu, their inner forms, the IconButton, its hint and its Button.
  const closed = screen.lastRender();
  assert.ok(closed.components <= 50 * 10 + 10, `closed: ${closed.components} components for 50 rows`);
  screen.rerender({});
  assert.equal(screen.lastRender().components, 0, 'the inline rowMenu leaves every row reusable');
  screen.press(screen.getByTestId('t-Row 7-more'));
  const open = screen.lastRender();
  assert.equal(screen.queryAll(node => node.props.role === 'menuitem').length, 3);
  // The table, that row and the panel with its three rows; the other 49 stand.
  assert.ok(open.components <= 25, `open: ${open.components} components`);
  assert.equal(open.nodes, closed.nodes + 14, 'the panel and nothing else');
  screen.escape();
  assert.ok(screen.lastRender().components <= 12, `closed again: ${screen.lastRender().components} components`);
});

test('Invoices: uncapped, the headings stick to the top of the page\'s scroll while the rows pass under them', async () => {
  const screen = await renderExample('Table/Table', 'Invoices');
  const [header] = screen.getByTestId('invoices').children;
  assert.equal(header.props.position, 'sticky');
  assert.equal(header.props.insetTop, 0);
  assert.equal(header.props.background, 'surface', 'opaque, so the rows do not show through');
});

test('Wide: the columns keep their floors and scroll sideways; the checkbox and the first column stay, opaque, where they rest', async () => {
  const screen = await renderExample('Table/Table', 'Wide');
  const [scroll] = screen.getByTestId('plans').children;
  assert.equal(scroll.tag, 'scroll');
  assert.equal(scroll.props.scrollAxis, 'horizontal');
  const [content] = scroll.children;
  assert.ok(content.props.width > 328, 'wider than a phone, so it scrolls');
  const [header] = content.children;
  assert.equal(header.props.position, 'sticky', 'the headings still stick to the page above');
  const [select, grid] = header.children;
  assert.match(grid.props.gridTemplateColumns, /^minmax\(80px,1fr\) minmax\(\d+px,1fr\)/, 'an fr column shares what is left over its floor');
  assert.match(grid.props.gridTemplateColumns, /minmax\(88px,2fr\)/, 'a share keeps its weight');
  assert.ok(!/minmax\(0px/.test(grid.props.gridTemplateColumns), 'a figure not yet measured floors at its text');
  for (const box of [select, rows(screen)[0].children[0]]) {
    assert.equal(box.props.position, 'sticky');
    assert.equal(box.props.insetInlineStart, 0);
    assert.equal(box.props.background, 'surface');
  }
  const [first, second] = [grid.children[0], grid.children[1]];
  assert.equal(first.props.insetInlineStart, undefined, 'unmeasured, the checkbox cell gives no place to hold at');
  // A finger's target makes the checkbox cell wider than its box: the column is held at the width drawn.
  // The box is its content's: 36 inside the cell's 16-point start inset.
  screen.layout(select, { width: 36, height: 44 });
  const [, heldGrid] = screen.getByTestId('plans').children[0].children[0].children[0].children;
  assert.equal(heldGrid.children[0].props.insetInlineStart, 52, 'held where it rests, after the checkbox cell as drawn');
  assert.equal(rows(screen)[0].children[1].children[0].props.insetInlineStart, 52);
  assert.equal(first.children[0].props.role, 'columnheader', 'a sort heading is held in a box of its own, whose background its hover tint cannot thin');
  assert.equal(first.props.marginInlineStart, -12, 'reaching back over the gap, so nothing scrolls by beside it');
  assert.equal(first.props.paddingInlineStart, 12);
  assert.equal(first.props.alignSelf, 'stretch');
  assert.equal(second.props.position, undefined, 'the other columns scroll');
  const cell = () => rows(screen)[0].children[1].children[0];
  assert.equal(cell().props.position, 'sticky');
  assert.equal(cell().props.background, 'surface');
  assert.equal(rows(screen)[0].children[1].children[1].props.position, undefined);
  await screen.toggle(screen.queryAll(node => node.tag === 'checkbox')[1]);
  assert.equal(cell().props.background, 'accent-soft', 'a checked row\'s held cell keeps the row\'s tint');
});

test('Selectable: in columns nothing is held; only layout="scroll" pins', async () => {
  const screen = await renderExample('Table/Table', 'Selectable');
  assert.ok(screen.queryAll(node => node.props.insetInlineStart !== undefined).length === 0);
  assert.ok(screen.queryAll(node => node.tag === 'scroll').length === 0);
});

test('Reorder: a grip ends each row and the headings keep its room; a drop moves the row by its key and is announced', async () => {
  const screen = await renderExample('Table/Table', 'Reorder');
  const grip = screen.getByTestId('escalation-Ben Okafor-grip');
  assert.deepEqual([grip.props.reorderHandle, grip.props.ariaLabel], [1, 'Move Ben Okafor']);
  const [header] = screen.queryAll(node => node.children.some(child => child.props.gridTemplateColumns !== undefined) && node.props.role !== 'row');
  assert.equal(header.children.at(-1).props.width, grip.props.width, 'the headings keep the grip\'s room');
  const [body] = screen.queryAll(node => node.props.onReorder !== undefined);
  assert.equal(body.children.length, 3, 'the rows, and only they, move');
  screen.reorder(body, 2, 0);
  const grips = screen.queryAll(node => node.props.reorderHandle === 1).map(node => node.testId);
  assert.deepEqual(grips, ['escalation-Chloé Martin-grip', 'escalation-Alexandra Papadopoulou-Vandersteen-grip', 'escalation-Ben Okafor-grip']);
  const [status] = screen.queryAll(node => node.tag === 'text' && node.props.role === 'status');
  assert.equal(textOf(status), 'Moved to place 1 of 3');
});

test('a sorted Table draws no grips', async () => {
  const screen = await renderPage(`
    import { Table } from '@liulidesign/core/Table';
    export function render() {
      return <page><Table label="T" columns={[{ field: 'a', header: 'A', sortable: true }]} rows={[{ a: 'x' }, { a: 'y' }]} onReorder={() => {}} sort={{ field: "a", direction: "ascending" }} /></page>;
    }`);
  assert.equal(screen.queryAll(node => node.props.reorderHandle).length, 0);
});

test('Reorder under maxHeight: the rows\' list takes the drop by row index', async () => {
  globalThis.moves = [];
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { Table } from '@liulidesign/core/Table';
    import { reorder } from '@liulidesign/core/reorder';
    export function render({ actions }) {
      const rows = useLocal(Array.from({ length: 30 }, (_, i) => ({ id: 'r' + i })));
      return <page><Table label="Rows" columns={[{ field: 'id', header: 'Id' }]} rows={rows.value} keyField="id" maxHeight={200} data-testid="t"
        hasMore loadMoreAction={() => new Promise(() => {})}
        onReorder={event => { actions.track(event); rows.set(reorder(rows.value, event)); }} /></page>;
    }`, { actions: { track: event => { moves.push([event.fromIndex, event.toIndex]); } } });
  const list = screen.queryAll(node => node.tag === 'list')[0];
  assert.ok(list.props.onReorder, 'the list the rows scroll in reorders');
  const grip = screen.getByTestId('t-r0-grip');
  assert.deepEqual([grip.props.reorderHandle, grip.props.ariaLabel], [1, 'Reorder item 1']);
  screen.reorder(list, 1, 25);
  assert.deepEqual(moves, [[1, 25]]);
  const [status] = screen.queryAll(node => node.tag === 'text' && node.props.role === 'status');
  assert.match(textOf(status), /^Moved to place 26 of 30/);
});

const expandOf = (screen, id) => screen.getByTestId(`${id}-expand`);
// The records in the order shown, by key: each row's own test id, past its checkbox, disclosure and details.
const keysOf = (screen, id) => rows(screen).map(function find(node) {
  const own = node.testId?.startsWith(`${id}-`) && !/-(select|expand|detail|more|menu|grip|group-.*)$/.test(node.testId) ? node.testId.slice(id.length + 1) : undefined;
  return own ?? node.children.map(find).find(Boolean);
}).filter(Boolean);
// A value made in the page's own context, compared by its content.
const plain = value => JSON.parse(JSON.stringify(value));

test('Expandable: a row with details starts with a disclosure named for it; a press shows the details under the row, inside its divider', async () => {
  const screen = await renderExample('Table/Table', 'Expandable');
  const toggle = () => expandOf(screen, 'expandable-INV-1042');
  assert.equal(toggle().tag, 'button');
  assert.deepEqual([toggle().props.ariaLabel, toggle().props.ariaExpanded], ['Details for Northwind', 0]);
  assert.equal(screen.queryAll(node => node.testId === 'expandable-INV-1044-expand').length, 0, 'an invoice without lines has nothing to open');
  assert.throws(() => screen.getByTestId('expandable-INV-1042-detail'));
  const [header] = screen.getByTestId('expandable').children;
  assert.equal(header.children.length, 2, 'the headings keep the disclosure\'s room');
  screen.press(toggle());
  assert.equal(toggle().props.ariaExpanded, 1);
  const detail = screen.getByTestId('expandable-INV-1042-detail');
  assert.equal(detail.props.role, 'gridcell');
  assert.deepEqual(detail.children[0].children.map(textOf), ['Brand workshop, 2 days', 'Travel']);
  const body = screen.getByTestId('expandable').children[1];
  assert.equal(detail.parent.parent.parent, body, 'the row and its details are one child of the body, so no divider falls between them');
  screen.press(toggle());
  assert.throws(() => screen.getByTestId('expandable-INV-1042-detail'));
});

test('openRows: held by the page, a press asks for the next set, in the rows\' order', async () => {
  globalThis.asked = [];
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { Table } from '@liulidesign/core/Table';
    export function render({ actions }) {
      const open = useLocal(['b']);
      return <page><Table keyField="id" label="T" data-testid="t" columns={[{ field: 'id', header: 'Id' }]} rows={[{ id: 'a' }, { id: 'b' }, { id: 'c' }]}
        renderRowDetail={row => <text>{'About ' + row.id}</text>} openRows={open.value} onOpenRowsChange={keys => { actions.ask(keys); open.set(keys); }} /></page>;
    }`, { actions: { ask: keys => { asked.push(keys); } } });
  assert.equal(textOf(screen.getByTestId('t-b-detail')), 'About b');
  screen.press(screen.getByTestId('t-c-expand'));
  screen.press(screen.getByTestId('t-a-expand'));
  assert.deepEqual(plain(asked), [['b', 'c'], ['a', 'b', 'c']]);
});

test('openRows: rows open but not shown, filtered out or on another page, stay open when a shown row toggles', async () => {
  globalThis.asked = [];
  const screen = await renderPage(`
    import { Table } from '@liulidesign/core/Table';
    export function render({ actions }) {
      return <page><Table keyField="id" label="T" data-testid="t" columns={[{ field: 'id', header: 'Id' }]} rows={[{ id: 'c' }, { id: 'd' }]}
        renderRowDetail={row => <text>{'About ' + row.id}</text>} openRows={['a', 'c']} onOpenRowsChange={keys => actions.ask(keys)} /></page>;
    }`, { actions: { ask: keys => { asked.push(keys); } } });
  screen.press(screen.getByTestId('t-d-expand'));
  screen.press(screen.getByTestId('t-c-expand'));
  assert.deepEqual(plain(asked), [['a', 'c', 'd'], ['a']]);
});

test('defaultOpenRows: a row open on another page is still open when the rows come back', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { Table } from '@liulidesign/core/Table';
    export function render() {
      const page = useLocal(0);
      const rows = page.value === 0 ? [{ id: 'a' }, { id: 'b' }] : [{ id: 'c' }];
      return <page><button data-testid="flip" onClick={() => page.set(1 - page.value)}><text>Flip</text></button>
        <Table keyField="id" label="T" data-testid="t" columns={[{ field: 'id', header: 'Id' }]} rows={rows} renderRowDetail={row => <text>{'About ' + row.id}</text>} /></page>;
    }`);
  screen.press(screen.getByTestId('t-a-expand'));
  await screen.press(screen.getByTestId('flip'));
  screen.press(screen.getByTestId('t-c-expand'));
  await screen.press(screen.getByTestId('flip'));
  assert.equal(textOf(screen.getByTestId('t-a-detail')), 'About a');
});

test('Tree: branches start collapsed; a press shows a level in, its rows read at their level and their first field set in', async () => {
  const screen = await renderExample('Table/Table', 'Tree', { env: { sizeClass: 'regular', viewport: { width: 1024, height: 768 } } });
  assert.deepEqual(keysOf(screen, 'tree'), ['Engineering', 'Design', 'Support']);
  assert.deepEqual([expandOf(screen, 'tree-Engineering').props.ariaLabel, expandOf(screen, 'tree-Engineering').props.ariaExpanded], ['Rows under Engineering', 0]);
  assert.equal(screen.queryAll(node => node.testId === 'tree-Support-expand').length, 0, 'a leaf has no disclosure');
  assert.equal(rows(screen)[0].props.ariaLevel, 1);
  screen.press(expandOf(screen, 'tree-Engineering'));
  assert.deepEqual(keysOf(screen, 'tree'), ['Engineering', 'Platform', 'Apps', 'Design', 'Support']);
  const platform = rows(screen)[1];
  assert.equal(platform.props.ariaLevel, 2);
  const name = screen.getByTestId('tree-Platform').children[0].children[0];
  assert.deepEqual([textOf(name), name.props.paddingInlineStart], ['Platform', 20]);
  assert.equal(screen.getByTestId('tree-Platform').children[1].children[0].props.paddingInlineStart, undefined, 'the other columns keep their place');
  screen.press(expandOf(screen, 'tree-Platform'));
  assert.equal(rows(screen)[2].props.ariaLevel, 3);
  screen.press(screen.getByTestId('tree-sort-spend'));
  assert.deepEqual(keysOf(screen, 'tree'), ['Support', 'Design', 'Engineering', 'Apps', 'Platform', 'Build tools', 'Runtime'], 'each level sorted on its own, under its parent');
  screen.press(expandOf(screen, 'tree-Engineering'));
  assert.deepEqual(keysOf(screen, 'tree'), ['Support', 'Design', 'Engineering']);
});

test('defaultOpenRows: the rows open at first, and the disclosures own them after', async () => {
  const screen = await renderPage(`
    import { Table } from '@liulidesign/core/Table';
    export function render() {
      return <page><Table keyField="id" label="T" data-testid="t" columns={[{ field: 'id', header: 'Id' }]} rows={[{ id: 'a' }, { id: 'b' }]}
        renderRowDetail={row => <text>{'About ' + row.id}</text>} defaultOpenRows={['b']} /></page>;
    }`);
  assert.equal(textOf(screen.getByTestId('t-b-detail')), 'About b');
  screen.press(screen.getByTestId('t-b-expand'));
  assert.throws(() => screen.getByTestId('t-b-detail'));
});

test('Tree stacked: a record\'s lines are set in by its level, once', async () => {
  const screen = await renderExample('Table/Table', 'Tree', { env: { sizeClass: 'compact' } });
  screen.press(expandOf(screen, 'tree-Engineering'));
  const [first, pairs] = screen.getByTestId('tree-Platform').children;
  assert.deepEqual([first.props.paddingInlineStart, pairs.props.paddingInlineStart, first.children[0].children[0].props.paddingInlineStart], [20, 20, undefined]);
});

test('rowChildren with checkboxes: checking every row checks the collapsed ones too', async () => {
  globalThis.asked = [];
  const screen = await renderPage(`
    import { Table } from '@liulidesign/core/Table';
    const rows = [{ id: 'a', kids: [{ id: 'a1' }, { id: 'a2' }] }, { id: 'b' }];
    export function render({ actions }) {
      return <page><Table keyField="id" label="T" data-testid="t" columns={[{ field: 'id', header: 'Id' }]} rows={rows} rowChildren={row => row.kids}
        checkedRows={[]} onCheckedRowsChange={keys => actions.ask(keys)} /></page>;
    }`, { actions: { ask: keys => { asked.push(keys); } } });
  screen.fire(screen.getByTestId('t-select-all'), 'onCheckedChange');
  assert.deepEqual(plain(asked), [['a', 'a1', 'a2', 'b']]);
  const lead = screen.getByTestId('t-a-select').parent.parent;
  assert.deepEqual([lead.children[0].tag, lead.children[0].props.ariaLabel], ['button', 'Rows under a'], 'the disclosure, then the checkbox');
});

test('checkedRows: checks on rows not shown survive a row toggle and select-all, and bulk actions get them all', async () => {
  globalThis.asked = [];
  globalThis.bulk = [];
  const screen = await renderPage(`
    import { Table } from '@liulidesign/core/Table';
    export function render({ actions }) {
      return <page><Table label="T" data-testid="t" keyField="id" columns={[{ field: 'id', header: 'Id' }]} rows={[{ id: 'c' }, { id: 'd' }]}
        checkedRows={['a', 'c']} onCheckedRowsChange={keys => actions.ask(keys)}
        bulkActions={[{ label: 'Go', onClick: keys => actions.go(keys) }]} /></page>;
    }`, { actions: { ask: keys => { asked.push(keys); }, go: keys => { bulk.push(keys); } } });
  assert.equal(screen.getByTestId('t-select-all').props.mixed, 1, 'one of the two shown rows');
  // checkedRows is fixed, so each change is heard against a, c.
  screen.fire(screen.getByTestId('t-d-select'), 'onCheckedChange');
  screen.fire(screen.getByTestId('t-c-select'), 'onCheckedChange');
  screen.fire(screen.getByTestId('t-select-all'), 'onCheckedChange');
  assert.deepEqual(plain(asked), [['a', 'c', 'd'], ['a'], ['a', 'c', 'd']]);
  assert.equal(textOf(screen.getByTestId('t-bulk').children[0]), '2 selected', 'a, from another page, counts');
  screen.press(screen.getByTestId('t-bulk-Go'));
  assert.deepEqual(plain(bulk), [['a', 'c']]);
});

test('rowChildren loading: a closed row asks nothing; open, a loading line asks once, a failure retries, the rows replace it', async () => {
  globalThis.asked = [];
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { Table } from '@liulidesign/core/Table';
    const rows = [{ id: 'a' }, { id: 'b' }, { id: 'c' }];
    export function render({ actions }) {
      const kids = useLocal({ a: 'loading', c: [] });
      return <page>
        <Table keyField="id" label="T" data-testid="t" columns={[{ field: 'id', header: 'Id' }]} rows={rows} rowChildren={row => (kids.value[row.id] === 'failed' ? { error: 'Offline', onRetry: () => kids.set({ ...kids.value, a: 'loading' }) } : kids.value[row.id])}
          onLoadRowChildren={row => actions.ask(row.id)} />
        <button aria-label="Fail" translate="no" data-testid="fail" onClick={() => kids.set({ ...kids.value, a: 'failed' })} />
        <button aria-label="Arrive" translate="no" data-testid="arrive" onClick={() => kids.set({ ...kids.value, a: [{ id: 'a1' }] })} />
      </page>;
    }`, { actions: { ask: id => { asked.push(id); } } });
  const none = id => screen.queryAll(node => node.testId === id).length === 0;
  const rowOf = id => expandOf(screen, id).parent.parent;
  assert.ok(none('t-a-loading'), 'closed: no loading line');
  assert.ok(none('t-b-expand'), 'undefined is a leaf');
  assert.ok(!none('t-c-expand'), '[] is a branch with no rows');
  screen.press(expandOf(screen, 't-a'));
  const line = () => screen.getByTestId('t-a-loading');
  assert.equal(textOf(line()), 'Loading rows');
  assert.equal(rowOf('t-a').props.ariaBusy, 1);
  screen.layout(line().children[0], { width: 300, height: 36 });
  screen.layout(line().children[0], { width: 280, height: 36 });
  assert.deepEqual(plain(asked), ['a'], 'once while it stays up');
  screen.press(screen.getByTestId('fail'));
  assert.ok(none('t-a-loading'));
  assert.equal(textOf(screen.getByTestId('t-a-failure')).startsWith('Offline'), true);
  assert.equal(rowOf('t-a').props.ariaBusy, undefined);
  screen.press(screen.getByTestId('t-a-failure-retry'));
  screen.layout(line().children[0], { width: 300, height: 36 });
  assert.deepEqual(plain(asked), ['a', 'a'], 'shown again, it asks again');
  screen.press(screen.getByTestId('arrive'));
  assert.ok(none('t-a-loading'));
  assert.ok(!none('t-a1'), 'the rows take its place');
  assert.equal(rowOf('t-a').props.ariaBusy, undefined);
});

test('renderRowDetail and rowChildren together fail to type-check; untyped, rowChildren wins and a warning says so once', async () => {
  const warned = [], warn = console.warn;
  console.warn = message => warned.push(String(message));
  try {
    const screen = await renderPage(`
      import { Table } from '@liulidesign/core/Table';
      export function render() { return <page><Table label="T" columns={[{ field: 'id', header: 'Id' }]} rows={[{ id: 'a' }]} renderRowDetail={() => <text>detail</text>} rowChildren={() => []} /></page>; }`);
    assert.equal(screen.queryAll(node => node.text === 'detail').length, 0);
    assert.equal(warned.filter(line => /renderRowDetail and rowChildren/.test(line)).length, 1);
  } finally {
    console.warn = warn;
  }
});

test('Grouped: a heading row per group, read with its count, in the order the groups first come; a sort orders inside each', async () => {
  const screen = await renderExample('Table/Table', 'Grouped');
  const heads = () => screen.queryAll(node => node.props.role === 'rowheader').map(node => node.props.ariaLabel);
  assert.deepEqual(heads(), ['Paid, 1 row', 'Due, 2 rows', 'Overdue, 1 row', 'Draft, 1 row']);
  assert.equal(screen.getByTestId('grouped-group-Due').props.role, 'row');
  const lines = () => screen.getByTestId('grouped').children[1].children.map(child => child.testId?.replace('grouped-', '') ?? child.children[0]?.testId?.replace('grouped-', ''));
  assert.deepEqual(lines(), ['group-Paid', 'INV-1042', 'group-Due', 'INV-1043', 'INV-1045', 'group-Overdue', 'INV-1044', 'group-Draft', 'INV-1046']);
  screen.press(screen.getByTestId('grouped-sort-amount'));
  screen.press(screen.getByTestId('grouped-sort-amount'));
  assert.deepEqual(lines(), ['group-Paid', 'INV-1042', 'group-Due', 'INV-1045', 'INV-1043', 'group-Overdue', 'INV-1044', 'group-Draft', 'INV-1046'], 'the groups stay; Due is ordered by amount, descending');
});

test('Grouped under maxHeight: the headings are rows of the list too', async () => {
  const screen = await renderPage(`
    import { Table } from '@liulidesign/core/Table';
    const rows = [{ id: 'a', g: 'X' }, { id: 'b', g: 'Y' }, { id: 'c', g: 'X' }];
    export function render() { return <page><Table label="T" data-testid="t" maxHeight={300} columns={[{ field: 'id', header: 'Id' }]} rows={rows} groupBy={row => row.g} /></page>; }`);
  assert.equal(listOf(screen).props.listCount, 5);
});

test('ColumnVisibility: the Columns menu lists the columns that can go; unchecking one hides it, and the last one shown stays', async () => {
  const screen = await renderExample('Table/Table', 'ColumnVisibility', { env: { sizeClass: 'regular', viewport: { width: 1024, height: 768 } } });
  const headings = () => textOf(screen.getByTestId('column-visibility').children[0].children[1]);
  assert.equal(headings(), 'PlanPer seatStorageUptime', 'History starts hidden');
  assert.equal(screen.getByTestId('column-visibility-Team').children.length, 4);
  screen.press(screen.getByTestId('column-visibility-columns'));
  const item = field => screen.getByTestId(`column-visibility-column-${field}`);
  assert.deepEqual(['price', 'storage', 'uptime', 'history'].map(field => item(field).props.ariaChecked), [1, 1, 1, 0], 'Plan cannot go, so it is not listed');
  assert.equal(screen.queryAll(node => node.testId === 'column-visibility-column-plan').length, 0);
  screen.press(item('storage'));
  assert.equal(headings(), 'PlanPer seatUptime');
  screen.press(item('history'));
  assert.equal(headings(), 'PlanPer seatUptimeHistory');
  assert.equal(screen.getByTestId('column-visibility-Team').children[3].props.ariaLabel, 'History: 1 year');
});

test('hiddenColumns: the last column shown cannot be hidden; a row keeps its key when its key column is hidden', async () => {
  const screen = await renderPage(`
    import { Table } from '@liulidesign/core/Table';
    export function render() {
      return <page><Table keyField="id" label="T" data-testid="t" columns={[{ field: 'id', header: 'Id', hideable: true }, { field: 'n', header: 'N', hideable: true }]} rows={[{ id: 'a', n: 1 }]} /></page>;
    }`);
  screen.press(screen.getByTestId('t-columns'));
  screen.press(screen.getByTestId('t-column-id'));
  assert.ok(screen.getByTestId('t-a'), 'keyed by id still');
  assert.equal(screen.getByTestId('t-column-n').props.enabled, 0, 'N is the last column shown');
});

test('BulkActions: no bar until a row is checked; then a toolbar counts them and its actions get the keys; clear unchecks them all', async () => {
  const screen = await renderExample('Table/Table', 'BulkActions');
  assert.equal(screen.queryAll(node => node.testId === 'bulk-bulk').length, 0);
  screen.toggle(screen.getByTestId('bulk-INV-1042-select'), true);
  screen.toggle(screen.getByTestId('bulk-INV-1044-select'), true);
  const bar = screen.getByTestId('bulk-bulk');
  assert.deepEqual([bar.props.role, bar.props.ariaLabel], ['toolbar', 'Selected rows']);
  assert.equal(textOf(bar.children[0]), '2 selected');
  assert.equal(bar.children[0].props.role, 'status');
  screen.press(screen.getByTestId('bulk-bulk-Send reminders'));
  assert.equal(textOf(screen.getByText('Reminded 2')), 'Reminded 2');
  screen.press(screen.getByTestId('bulk-bulk-Delete'));
  assert.deepEqual(keysOf(screen, 'bulk'), ['INV-1043', 'INV-1045', 'INV-1046']);
  assert.equal(screen.queryAll(node => node.testId === 'bulk-bulk').length, 0, 'nothing checked: the bar goes');
  screen.toggle(screen.getByTestId('bulk-INV-1043-select'), true);
  screen.press(screen.getByTestId('bulk-bulk-clear'));
  assert.equal(screen.getByTestId('bulk-INV-1043-select').props.checked, 0);
});

test('Resizable: each resizable heading ends in an edge a keyboard steps and a pointer drags; a share becomes points and the width is reported', async () => {
  const screen = await renderExample('Table/Table', 'Resizable', { env: { sizeClass: 'regular', viewport: { width: 1024, height: 768 } } });
  const table = () => screen.getByTestId('resizable');
  screen.layout(table(), { width: 700, height: 300 });
  const edge = field => screen.getByTestId(`resizable-resize-${field}`);
  const template = () => text(table().children[0].props.gridTemplateColumns);
  assert.notEqual(table().children[0].props.ariaHidden, 1, 'the edges are reached');
  assert.deepEqual([edge('joined').props.ariaLabel, edge('joined').props.ariaValueNow, edge('joined').props.ariaValueMin], ['Resize Joined', 112, 48]);
  assert.equal(edge('joined').props.cursor, 'col-resize', 'a mouse over the edge shows the resize arrows');
  screen.adjust(edge('joined'), 'increment');
  assert.match(template(), /128px$/);
  assert.equal(textOf(screen.getByText('joined: 128 pt')), 'joined: 128 pt');
  // A share drags from its width as drawn.
  screen.layout(edge('name').parent, { width: 200, height: 20 });
  screen.pointer(edge('name'), { phase: 'down', x: 0, y: 0 });
  screen.pointer(edge('name'), { phase: 'move', x: 40, y: 0 });
  assert.match(template(), /^240px minmax\(0,1fr\) 128px$/);
  assert.throws(() => screen.getByText('name: 240 pt'), 'reported when the drag ends');
  screen.pointer(edge('name'), { phase: 'up', x: 60, y: 0 });
  assert.match(template(), /^260px /);
  assert.ok(screen.getByText('name: 260 pt'));
  assert.equal(screen.getByTestId('resizable-Ben Okafor').props.gridTemplateColumns, table().children[0].props.gridTemplateColumns, 'the rows follow the headings');
  screen.pointer(edge('role'), { phase: 'down', x: 0, y: 0 });
  screen.pointer(edge('role'), { phase: 'move', x: -900, y: 0 });
  assert.match(template(), /^260px 48px /, 'no narrower than 48 points');
});

test('a dragged width holds until the page gives the column a new width', async () => {
  const screen = await renderPage(`
    import { Table } from '@liulidesign/core/Table';
    import { useLocal } from '@lingxia/view';
    export function render() {
      const width = useLocal(112);
      return <page>
        <Table label="T" data-testid="t" layout="columns" keyField="id" rows={[{ id: 'a', n: 1 }]}
          columns={[{ field: 'id', header: 'Id' }, { field: 'n', header: 'N', width: width.value, resizable: true }]} />
        <button data-testid="reset" onClick={() => width.set(width.value === 112 ? 96 : 112)}><text>Reset</text></button>
      </page>;
    }`, { env: { sizeClass: 'regular', viewport: { width: 1024, height: 768 } } });
  screen.layout(screen.getByTestId('t'), { width: 700, height: 300 });
  const template = () => text(screen.getByTestId('t').children[0].props.gridTemplateColumns);
  screen.adjust(screen.getByTestId('t-resize-n'), 'increment');
  assert.match(template(), /128px$/);
  screen.press(screen.getByTestId('reset'));
  assert.match(template(), /96px$/, 'the page\'s new width replaces the drag');
});

test('layout="scroll" with details: the disclosure is held at the start with the checkbox, and the details keep the table\'s width, held too', async () => {
  const screen = await renderPage(`
    import { Table } from '@liulidesign/core/Table';
    const rows = [{ id: 'a', b: 'x', c: 'y', d: 'z' }];
    export function render() {
      return <page><Table keyField="id" label="T" data-testid="t" layout="scroll" columns={['id', 'b', 'c', 'd'].map(field => ({ field, header: field, minWidth: 160 }))} rows={rows}
        renderRowDetail={() => <text>More</text>} checkedRows={[]} onCheckedRowsChange={() => {}} /></page>;
    }`);
  screen.layout(screen.getByTestId('t'), { width: 328, height: 400 });
  const lead = () => screen.getByTestId('t-a-expand').parent;
  assert.deepEqual([lead().props.position, lead().props.insetInlineStart, lead().props.background], ['sticky', 0, 'surface']);
  screen.press(screen.getByTestId('t-a-expand'));
  const detailRow = screen.getByTestId('t-a-detail').parent;
  assert.deepEqual([detailRow.props.position, detailRow.props.width], ['sticky', 326]);
});

test('A table in centered text: a summary keeps its column\'s side, as the cells under it do', async () => {
  const screen = await renderPage(`
    import { Table } from '@liulidesign/core/Table';
    export function render() {
      return <page><Table keyField="id" label="T" data-testid="t" layout="columns" className="text-center" rows={[{ id: 'a', n: 2 }]}
        columns={[{ field: 'id', header: 'Id', summary: () => 'One row' }, { field: 'n', header: 'N', align: 'end', summary: () => '2 in all' }]} /></page>;
    }`);
  const sides = text => [screen.getByText(text), screen.getByText(text).parent].map(node => node.props.textAlign);
  assert.deepEqual(['One row', 'a'].map(sides), [['match-parent', 'start'], ['match-parent', 'start']]);
  assert.deepEqual(['2 in all', '2'].map(sides), [['match-parent', 'end'], ['match-parent', 'end']]);
});
