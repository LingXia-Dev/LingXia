import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { described, renderExample, renderPage, isSpinner } from '../testing/harness.mjs';

const results = (screen, id) => screen.getByTestId(`${id}-results`);
const rows = screen => screen.queryAll(node => node.props.role === 'listitem').length;

test('Notes: a search editor named by its label; typing narrows the list and the results line says what is left', async () => {
  const screen = await renderExample('SearchField/SearchField', 'Notes');
  const field = () => screen.getByTestId('notes');
  assert.equal(field().tag, 'input');
  assert.equal(field().props.ariaLabel, 'Search notes');
  assert.equal(field().props.enterKeyHint, 'search');
  assert.equal(screen.queryAll(node => node.tag === 'text' && node.text === 'Search notes').length, 0, 'the label is not drawn by default');
  assert.equal(results(screen, 'notes').props.role, 'status');
  assert.equal(textOf(results(screen, 'notes')), '', 'mounted and empty before a search, so the first result is announced');
  assert.equal(rows(screen), 6);

  screen.type(field(), 're');
  assert.equal(rows(screen), 3);
  assert.equal(textOf(results(screen, 'notes')), '3 of 6 notes');
  assert.equal(results(screen, 'notes').props.opacity, undefined, 'the line is drawn');
  screen.type(field(), 'zebra');
  assert.equal(textOf(results(screen, 'notes')), 'No notes match');
  const clear = screen.queryAll(node => node.tag === 'button' && node.props.ariaLabel === 'Clear search');
  assert.equal(clear.length, 1);
  screen.press(clear[0]);
  assert.equal(rows(screen), 6);
  assert.equal(screen.queryAll(node => node.tag === 'button' && node.props.ariaLabel === 'Clear search').length, 0, 'no clear button without text');
});

test('Loading: busy, with a spinner where the magnifier was', async () => {
  const screen = await renderExample('SearchField/SearchField', 'Loading');
  const field = screen.getByTestId('catalogue');
  const root = screen.queryAll(node => node.props.ariaBusy === 1)[0];
  assert.ok(root, 'the field is reported busy');
  assert.equal(screen.queryAll(isSpinner).length, 1);
  assert.equal(textOf(results(screen, 'catalogue')), 'Searching');
  assert.equal(field.props.ariaLabel, 'Search the catalogue');
});

test('Labeled and Sizes: the label can be drawn; three heights', async () => {
  const labeled = await renderExample('SearchField/SearchField', 'Labeled');
  assert.equal(labeled.queryAll(node => node.tag === 'text' && node.text === 'Find an order').length, 1);
  const sizes = await renderExample('SearchField/SearchField', 'Sizes');
  const height = id => sizes.getByTestId(id).parent.props.minHeight ?? sizes.getByTestId(id).props.minHeight;
  assert.deepEqual([height('small'), height('large')], [32, 48]);
});

test('states: a result kept for assistive tech stays out of sight; disabled takes no typing', async () => {
  const filled = await renderExample('SearchField/SearchField', 'StateFilled');
  assert.equal(textOf(results(filled, 'filled')), '1 of 6 notes');
  const hidden = await renderPage(`
    import { SearchField } from '@liulidesign/core/SearchField';
    export function render() { return <page><SearchField label="Search" labelHidden clearLabel="Clear" value="a" onChange={() => {}} resultsLabel="4 results" resultsLabelHidden data-testid="quiet" /></page>; }
  `);
  const line = results(hidden, 'quiet');
  assert.deepEqual([textOf(line), line.props.opacity, line.props.role], ['4 results', 0, 'status'], 'read, not drawn');
  const disabled = (await renderExample('SearchField/SearchField', 'StateDisabled')).getByTestId('disabled');
  assert.equal(disabled.props.enabled, 0);
});

test('natural width: in a row the field is as wide as twenty characters of its text plus its edges and magnifier, as a native search input; in a column it fills', async () => {
  const screen = await renderExample('SearchField/SearchField', 'Sizes');
  const struts = screen.queryAll(node => node.tag === 'text' && node.text === '0'.repeat(20));
  const editors = screen.queryAll(node => node.tag === 'input');
  assert.equal(struts.length, editors.length);
  struts.forEach((strut, index) => {
    const { height, opacity, overflow, whiteSpace, paddingInlineStart, paddingInlineEnd, ariaHidden, fontSize } = strut.props;
    assert.deepEqual([height, opacity, overflow, whiteSpace, ariaHidden], [0, 0, 'hidden', 'nowrap', 1], 'unseen, unread, no taller than nothing');
    assert.deepEqual([paddingInlineStart, paddingInlineEnd], [37, 13], 'border, inset and magnifier before; inset and border after');
    assert.equal(fontSize, editors[index].props.fontSize, 'the characters are the editor\'s, so the width grows with the text');
    assert.deepEqual([strut.parent.props.alignSelf, strut.parent.props.minWidth], ['stretch', 0], 'fills a column; a row may shrink it');
  });
  assert.deepEqual([...new Set(struts.map(strut => strut.props.fontSize))].length, 3, 'three sizes');
});

const found = screen => screen.queryAll(node => node.props.role === 'listitem').map(textOf);
const filters = screen => {
  const out = [];
  for (let index = 0; ; index++) {
    try { out.push(screen.getByTestId(`orders-filter-${index}`)); } catch { return out; }
  }
};
const filterNames = screen => filters(screen).map(textOf);
// A filter's own button, which opens its panel; the other is its remove button.
const open = (screen, index) => screen.press(screen.queryAll(node => node.parent === filters(screen)[index] && node.props.ariaLabel === textOf(filters(screen)[index]))[0]);

test('Orders: each filter reads as a sentence, and the list is what all of them and the text leave', async () => {
  const screen = await renderExample('SearchField/SearchField', 'Orders');
  assert.deepEqual(filterNames(screen), ['Status is Open', 'Placed in the last 90 days']);
  assert.deepEqual(found(screen), ['A-1041 · North Bakery · 180', 'A-1027 · Green Cycles · 95']);
  screen.type(screen.getByTestId('orders'), 'green');
  assert.deepEqual(found(screen), ['A-1027 · Green Cycles · 95']);
});

test('Orders: a filter\'s panel changes its condition and value; a date switches between a span and a day', async () => {
  const screen = await renderExample('SearchField/SearchField', 'Orders');
  open(screen, 1);
  screen.press(screen.queryAll(node => node.props.role === 'radio' && textOf(node) === '30 days')[0]);
  screen.press(screen.getByTestId('orders-apply'));
  assert.deepEqual(filterNames(screen), ['Status is Open', 'Placed in the last 30 days']);
  assert.deepEqual(found(screen), ['A-1041 · North Bakery · 180']);
  open(screen, 1);
  screen.press(screen.queryAll(node => node.props.role === 'radio' && textOf(node) === 'before')[0]);
  assert.equal(screen.getByTestId('orders-apply').props.enabled, 0, 'a day is chosen before it applies');
});

test('Orders: in a language whose words run 40% longer, the panel\'s Remove and Apply wrap in its width rather than run past it', async () => {
  const screen = await renderExample('SearchField/SearchField', 'Orders', { env: { language: 'en-XA' } });
  open(screen, 1);
  const apply = screen.getByTestId('orders-apply');
  assert.match(textOf(apply), /^\[Áþþļý~+\]$/, 'Liuli\'s own words come padded under en-XA');
  assert.equal(apply.parent.props.flexWrap, 'wrap');
});

test('Orders: the filter button adds a field\'s filter; Remove and Backspace take filters back', async () => {
  const screen = await renderExample('SearchField/SearchField', 'Orders');
  screen.press(screen.getByTestId('orders-add'));
  screen.press(screen.getByTestId('orders-field-total'));
  screen.press(screen.queryAll(node => node.props.role === 'radio' && textOf(node) === 'is more than')[0]);
  screen.type(screen.getByTestId('orders-value'), '100');
  screen.press(screen.getByTestId('orders-apply'));
  assert.deepEqual(filterNames(screen), ['Status is Open', 'Placed in the last 90 days', 'Total is more than 100']);
  assert.deepEqual(found(screen), ['A-1041 · North Bakery · 180']);
  open(screen, 0);
  screen.press(screen.getByTestId('orders-remove'));
  assert.deepEqual(filterNames(screen), ['Placed in the last 90 days', 'Total is more than 100']);
  screen.key(screen.getByTestId('orders'), 'Backspace');
  assert.deepEqual(filterNames(screen), ['Placed in the last 90 days']);
  assert.deepEqual(found(screen), ['A-1041 · North Bakery · 180', 'A-1038 · Harbor Books · 64', 'A-1032 · North Bakery · 420', 'A-1027 · Green Cycles · 95']);
});

const matchRows = screen => screen.queryAll(node => node.props.role === 'option' && node.testId?.startsWith('orders-'));

test('Orders: typed text that names a status offers it as a filter; picking one adds it and empties the text', async () => {
  const screen = await renderExample('SearchField/SearchField', 'Orders');
  screen.type(screen.getByTestId('orders'), 'ship');
  assert.deepEqual(matchRows(screen).map(textOf), ['Status is Shipped']);
  screen.press(screen.getByTestId('orders-match-status-shipped'));
  assert.deepEqual(filterNames(screen), ['Status is Open', 'Placed in the last 90 days', 'Status is Shipped']);
  assert.equal(screen.getByTestId('orders').props.inputValue, '');
  assert.deepEqual(matchRows(screen), []);
});

test('Orders: three matches to a field, then a More row that opens the field\'s panel', async () => {
  const screen = await renderExample('SearchField/SearchField', 'Orders');
  // "e" is in every status but Open's, which is already a filter, so three show.
  screen.type(screen.getByTestId('orders'), 'e');
  assert.deepEqual(matchRows(screen).map(textOf), ['Status is Shipped', 'Status is Delivered', 'Status is Canceled']);
  screen.press(screen.getByTestId('orders-filter-0-remove'));
  assert.deepEqual(matchRows(screen).map(textOf), ['Status is Open', 'Status is Shipped', 'Status is Delivered', 'More in Status…']);
  screen.press(screen.getByTestId('orders-more-status'));
  assert.ok(screen.getByTestId('orders-apply'), 'the panel opens on Status');
  assert.deepEqual(matchRows(screen), [], 'the matches give way to the panel');
});

test('Orders: the arrows move through the matches while focus stays in the text; Enter adds one, Escape hides them', async () => {
  const screen = await renderExample('SearchField/SearchField', 'Orders');
  const editor = () => screen.getByTestId('orders');
  screen.type(editor(), 'e');
  screen.key(editor(), 'ArrowDown');
  screen.key(editor(), 'ArrowDown');
  screen.key(editor(), 'Enter');
  assert.deepEqual(filterNames(screen), ['Status is Open', 'Placed in the last 90 days', 'Status is Delivered']);
  screen.type(editor(), 'e');
  screen.key(editor(), 'Escape');
  assert.deepEqual(matchRows(screen), []);
  assert.equal(editor().props.inputValue, 'e', 'the text stays');
});

test('description and info: the help text describes the field, plain or with filters, and the info button follows the label', async () => {
  for (const filters of ['', 'filters={{ fields: [{ id: "status", label: "Status", kind: "choice", options: [{ value: "open", label: "Open" }] }], value: [], onChange: () => {} }}']) {
    const screen = await renderPage(`
      import { SearchField } from '@liulidesign/core/SearchField';
      export function render() {
        return <page><SearchField label="Search orders" value="" onChange={() => {}} description="By number or name." info={{ label: 'About search', content: 'Searches the last year.' }} ${filters} data-testid="orders" /></page>;
      }`);
    assert.deepEqual(described(screen, screen.getByTestId(filters ? 'orders-box' : 'orders')), ['By number or name.']);
    assert.equal(screen.queryAll(node => node.props.ariaLabel === 'About search').length, 1);
  }
});

test('finishing before a controlled value comes back does not repeat a search', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { SearchField } from '@liulidesign/core/SearchField';
    export function render() {
      const log = useLocal('');
      return <page>
        <SearchField label="Search" data-testid="q" value="" onChange={() => {}} onSearch={value => log.set(log.value + '[' + value + ']')} />
        <text data-testid="log">{log.value}</text>
      </page>;
    }`);
  screen.type(screen.getByTestId('q'), 'ni', { composing: true });
  screen.advance(400);
  screen.type(screen.getByTestId('q'), 'ni');
  screen.advance(400);
  assert.equal(screen.getByTestId('log').text, '[ni]');
});

test('onSearch runs once typing pauses, and at once on a clear', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { SearchField } from '@liulidesign/core/SearchField';
    export function render() {
      const query = useLocal('');
      const searched = useLocal('');
      return <page>
        <SearchField label="Search notes" bind={query} searchDelayMs={300} onSearch={value => searched.set(searched.value + '[' + value + ']')} data-testid="q" />
        <text data-testid="searched">{searched.value}</text>
      </page>;
    }
  `);
  const searched = () => screen.getByTestId('searched').text;
  screen.type(screen.getByTestId('q'), 'a');
  screen.advance(100);
  screen.type(screen.getByTestId('q'), 'ab', { composing: true });
  screen.advance(200);
  assert.equal(searched(), '', 'still typing');
  screen.advance(150);
  assert.equal(searched(), '[ab]', 'one search for the pause');
  screen.type(screen.getByTestId('q'), 'ab');
  screen.advance(300);
  assert.equal(searched(), '[ab]', 'finishing as typed does not search again');
  screen.press(screen.getByTestId('q-clear'));
  assert.equal(searched(), '[ab][]');
});

test('Orders: the editor is a combobox naming the match list, so a tap on a match keeps focus and the keyboard in the text', async () => {
  const screen = await renderExample('SearchField/SearchField', 'Orders');
  const editor = () => screen.getByTestId('orders');
  assert.deepEqual([editor().props.role, editor().props.ariaExpanded], ['combobox', 0]);
  screen.type(editor(), 'ship');
  assert.equal(editor().props.ariaExpanded, 1);
  const [list] = screen.queryAll(node => node.props.elementId === editor().props.ariaControls);
  assert.equal(list.props.role, 'listbox');
  const inside = (node, target) => node === target || node.children.some(child => inside(child, target));
  assert.ok(inside(list, screen.getByTestId('orders-match-status-shipped')), 'the match a tap lands on is inside the list the editor names');
});
