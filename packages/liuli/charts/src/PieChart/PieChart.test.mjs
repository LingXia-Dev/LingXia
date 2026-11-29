import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing';
import { renderExample, renderPage } from '../testing/harness.mjs';
// Wire props arrive decoded since ABI 2, built in the page's realm; this copies them into the test's.
const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));

const ring = screen => screen.queryAll(node => node.tag === 'vector' && node.props.gridColumn === '1')[0];
const slices = screen => wire(ring(screen).props.vectorSource).paths;
const centre = screen => textOf(screen.queryAll(node => node.props.role === 'status')[0]);
/** The radius of a path's first arc. */
const rim = path => Number(/A([\d.]+) /.exec(path.d)[1]);

test('Spending: a ring of gapped slices in series colours, the total in the hole, and the legend as the reading', async () => {
  const screen = await renderExample('PieChart/PieChart', 'Spending');
  assert.equal(screen.getByTestId('spending').props.accessibilityLabel, 'Spending by category');
  const paths = slices(screen);
  assert.deepEqual(paths.map(path => path.fill), ['chart-1', 'chart-2', 'chart-3', 'chart-4', 'chart-5']);
  assert.ok(paths.every(path => rim(path) === 46 && /A29 29 /.test(path.d)), 'every slice runs from the hole to the rim');
  const start = d => /^M([\d.]+) ([\d.]+)/.exec(d).slice(1).map(Number);
  assert.deepEqual(start(paths[0].d), [50.8, 4.01], 'the first slice starts at the top, moved in by half the gap');
  assert.match(paths[4].d, /A46 46 0 0 1 49\.2 4\.01/, 'and the last ends half a gap short of it');
  assert.deepEqual([ring(screen).props.width, ring(screen).props.height], [176, 176], 'the ring is as tall as the medium plot');
  assert.equal(centre(screen), 'Total$2,860');
  screen.getByText('5 parts, $2,860 in all. Largest: Rent, $1,450, 51%. Smallest: Leisure, $180, 6%.');
  const legend = screen.getByTestId('spending-legend');
  assert.equal(legend.props.role, 'list');
  assert.deepEqual(legend.children.map(textOf), ['Rent$1,45051%', 'Food$62022%', 'Transport$2107%', 'Leisure$1806%', 'Savings$40014%']);
  assert.equal(screen.getByText('$1,450').props.fontVariantNumeric, 'tabular-nums');
});

test('Spending: a legend row chooses its part: the slice grows, the others step back, the hole and the row say which', async () => {
  const screen = await renderExample('PieChart/PieChart', 'Spending');
  const row = key => screen.getByTestId(`spending-legend-${key}`);
  assert.equal(row('Food').tag, 'button');
  assert.equal(row('Food').props.minHeight, 36);
  assert.equal(row('Food').props.statePressed, 0);
  screen.press(row('Food'));
  assert.equal(row('Food').props.statePressed, 1);
  assert.equal(row('Food').props.background, 'text/6');
  const paths = slices(screen);
  assert.deepEqual(paths.map(path => path.fill), ['chart-1/35', 'chart-2', 'chart-3/35', 'chart-4/35', 'chart-5/35']);
  assert.deepEqual(paths.map(rim), [46, 50, 46, 46, 46]);
  assert.equal(centre(screen), 'Food$620');
  screen.press(row('Food'));
  assert.equal(row('Food').props.statePressed, 0);
  assert.equal(centre(screen), 'Total$2,860');
  // The smallest slice, 6% of the ring, is chosen through a row as tall and wide as any other.
  assert.deepEqual([row('Leisure').props.minHeight, row('Leisure').parent.parent.props.alignSelf], [36, 'stretch']);
  screen.press(row('Leisure'));
  assert.equal(centre(screen), 'Leisure$180');
  assert.deepEqual(slices(screen).map(rim), [46, 46, 46, 50, 46]);
});

test('Solid: every slice is cut back from its neighbours, so the gaps show whatever surface the chart sits on', async () => {
  const screen = await renderExample('PieChart/PieChart', 'Solid');
  const paths = slices(screen);
  const start = d => /^M([\d.]+) ([\d.]+)/.exec(d).slice(1).map(Number);
  // The rim is drawn in two halves; its end is where the second one ends.
  const end = d => [...d.matchAll(/A46 46 0 [01] 1 ([\d.]+) ([\d.]+)/g)].at(-1).slice(1).map(Number);
  for (const [index, path] of paths.entries()) {
    const next = paths[(index + 1) % paths.length];
    const gap = Math.hypot(start(next.d)[0] - end(path.d)[0], start(next.d)[1] - end(path.d)[1]);
    assert.ok(Math.abs(gap - 1.6) < 0.05, `the gap after slice ${index} is ${gap} of 100 units`);
    assert.ok(!/surface|canvas|#/.test(JSON.stringify(path)), 'no slice paints a background colour');
  }
});

test('Solid: slices meet short of the centre, no hole text, and the legend rows are not buttons without onChange', async () => {
  const screen = await renderExample('PieChart/PieChart', 'Solid');
  const paths = slices(screen);
  assert.equal(paths.length, 4);
  assert.ok(paths.every(path => !/A29 /.test(path.d) && /L[\d.]+ [\d.]+Z$/.test(path.d)));
  assert.equal(screen.queryAll(node => node.props.role === 'status').length, 0);
  assert.equal(screen.queryAll(node => node.tag === 'button').length, 0);
  assert.equal(screen.getByTestId('storage-legend').children.length, 4);
});

test('Merged: the four largest keep a slice and the rest share one neutral slice, named by the app', async () => {
  const screen = await renderExample('PieChart/PieChart', 'Merged');
  assert.deepEqual(slices(screen).map(path => path.fill), ['chart-1', 'chart-2', 'chart-3', 'chart-4', 'line-strong']);
  const rows = screen.getByTestId('languages-legend').children.map(textOf);
  assert.equal(rows.length, 5);
  assert.equal(rows[4], 'Other1,63016%');
  assert.equal(centre(screen), 'Readers10,210');
});

test('parts without a positive amount are left out; without otherLabel every part is drawn', async () => {
  const screen = await renderPage(`
    import { PieChart } from '@liulidesign/charts/PieChart';
    const rows = [{ k: 'a', v: 3 }, { k: 'b', v: 0 }, { k: 'c', v: null }, { k: 'd', v: 1 }, { k: 'e', v: 1 }, { k: 'f', v: 1 }, { k: 'g', v: 1 }, { k: 'h', v: 1 }];
    export function render() { return <page><PieChart rows={rows} nameField="k" valueField="v" label="Parts" data-testid="pie" /></page>; }
  `);
  assert.equal(slices(screen).length, 6);
  assert.deepEqual(screen.getByTestId('pie-legend').children.map(textOf), ['a3', 'd1', 'e1', 'f1', 'g1', 'h1']);
  assert.deepEqual(slices(screen).map(path => path.fill).slice(4), ['chart-5', 'chart-6'], 'a sixth part takes the sixth chart colour');
});

test('states: a part chosen from outside; one part is a whole ring; loading, empty and error replace the plot', async () => {
  const selected = await renderExample('PieChart/PieChart', 'StateSelected');
  assert.equal(centre(selected), 'Apps21 GB');
  assert.deepEqual(slices(selected).map(rim), [46, 50, 46, 46]);
  const whole = slices(await renderExample('PieChart/PieChart', 'StateWhole'));
  assert.deepEqual([whole.length, whole[0].fill, whole[0].stroke, whole[0].strokeWidth], [1, 'none', 'chart-1', 17]);
  assert.equal((await renderExample('PieChart/PieChart', 'StateLoading')).getByTestId('loading').props.stateBusy, 1);
  (await renderExample('PieChart/PieChart', 'StateEmpty')).getByText('Nothing stored yet');
  const error = await renderExample('PieChart/PieChart', 'StateError');
  assert.equal(error.getByText('Storage could not be read.').props.role, 'alert');
  assert.equal(error.queryAll(node => node.tag === 'vector').length, 1, 'the error mark alone: no plot');
});

test('At large text: words that would cross the ring go under it, and the plot grows to hold them', async () => {
  const screen = await renderExample('PieChart/PieChart', 'Spending');
  const status = () => screen.queryAll(node => node.props.role === 'status')[0];
  const ghost = () => screen.queryAll(node => node.tag === 'text' && node.props.opacity === 0 && node.text === '$2,860')[0];
  assert.ok(ghost(), 'the figure is laid out unseen at its own width');
  screen.layout(ring(screen), { width: 176, height: 176 });
  screen.layout(ghost(), { width: 50, height: 21 });
  screen.layout(status(), { width: 50, height: 37 });
  assert.equal(status().parent, ring(screen).parent, 'it fits in the 102 pt hole');
  screen.layout(ghost(), { width: 96, height: 40 });
  screen.layout(status(), { width: 96, height: 72 });
  assert.equal(status().parent, ring(screen).parent.parent, 'under the ring, out of its cell');
  assert.equal(status().props.paddingTop, 8);
  assert.equal(status().parent.props.height, undefined, 'the plot takes the height of the ring and the words');
  assert.equal(centre(screen), 'Total$2,860');
});

test('past 24 parts without otherLabel the rest are one part named Other; a maxParts that is not a number keeps five', async () => {
  const many = await renderPage(`
    import { PieChart } from '@liulidesign/charts/PieChart';
    const rows = Array.from({ length: 30 }, (_, index) => ({ k: 'p' + index, v: 1 }));
    export function render() { return <page><PieChart rows={rows} nameField="k" valueField="v" label="Parts" data-testid="pie" /></page>; }
  `);
  const rows = many.getByTestId('pie-legend').children.map(textOf);
  assert.deepEqual([rows.length, rows.at(-1)], [24, 'Other7']);
  const odd = await renderPage(`
    import { PieChart } from '@liulidesign/charts/PieChart';
    const rows = Array.from({ length: 8 }, (_, index) => ({ k: 'p' + index, v: 1 }));
    export function render() { return <page><PieChart rows={rows} nameField="k" valueField="v" label="Parts" otherLabel="Rest" maxParts={NaN} data-testid="pie" /></page>; }
  `);
  assert.deepEqual(odd.getByTestId('pie-legend').children.map(textOf), ['p01', 'p11', 'p21', 'p31', 'p41', 'Rest3']);
});

test('without a legend each part is still read with its amount and share', async () => {
  const screen = await renderPage(`
    import { PieChart } from '@liulidesign/charts/PieChart';
    const rows = [{ k: 'Rent', v: 3 }, { k: 'Food', v: 1 }];
    export function render() { return <page><PieChart rows={rows} nameField="k" valueField="v" label="Spending" legendPosition="none" formatShare={share => Math.round(share * 100) + '%'} /></page>; }
  `);
  const list = screen.queryAll(node => node.props.role === 'list' && node.props.accessibilityLabel === 'Spending')[0];
  assert.deepEqual(list.children.map(textOf), ['Rent: 3, 75%', 'Food: 1, 25%']);
});

test('without a legend a chart that can choose a part offers each part to choose, as its legend would', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { PieChart } from '@liulidesign/charts/PieChart';
    const rows = [{ k: 'Rent', v: 3 }, { k: 'Food', v: 1 }];
    export function render() {
      const chosen = useLocal<string | null>('chosen', null);
      return <page><PieChart rows={rows} nameField="k" valueField="v" label="Spending" legendPosition="none" bind={chosen} data-testid="pie" /><text data-testid="chosen">{chosen.value ?? 'none'}</text></page>;
    }
  `);
  const part = key => screen.getByTestId(`pie-part-${key}`);
  assert.equal(part('Food').tag, 'button');
  assert.equal(textOf(part('Food')), 'Food: 1');
  screen.press(part('Food'));
  assert.equal(textOf(screen.getByTestId('chosen')), 'Food');
  assert.equal(part('Food').props.statePressed, 1);
  screen.press(part('Food'));
  assert.equal(textOf(screen.getByTestId('chosen')), 'none');
});

test('rows that share a key, or are keyed like the remainder, each keep a slice and a legend row', async () => {
  const screen = await renderPage(`
    import { PieChart } from '@liulidesign/charts/PieChart';
    const rows = [{ k: 'a', id: 'same', v: 1 }, { k: 'b', id: 'same', v: 2 }, { k: 'c', id: '__other', v: 3 }, { k: 'd', id: '', v: 4 }, { k: 'e', v: 1 }, { k: 'f', v: 1 }, { k: 'g', v: 1 }];
    export function render() { return <page><PieChart rows={rows} nameField="k" valueField="v" keyField="id" otherLabel="Rest" maxParts={4} data-testid="pie" /></page>; }
  `);
  assert.deepEqual(screen.getByTestId('pie-legend').children.map(textOf), ['a1', 'b2', 'c3', 'd4', 'Rest3']);
});

test('with defaultValue the chart keeps its own choice, and the legend rows choose', async () => {
  const screen = await renderPage(`
    import { PieChart } from '@liulidesign/charts/PieChart';
    const rows = [{ k: 'Rent', v: 3 }, { k: 'Food', v: 1 }];
    export function render() { return <page><PieChart rows={rows} nameField="k" valueField="v" label="Spending" defaultValue="Rent" data-testid="pie" /></page>; }
  `);
  const row = key => screen.getByTestId(`pie-legend-${key}`);
  assert.deepEqual([row('Rent').props.statePressed, row('Food').props.statePressed], [1, 0]);
  screen.press(row('Food'));
  assert.deepEqual([row('Rent').props.statePressed, row('Food').props.statePressed], [0, 1]);
});

test('totalLabel: a donut names its total "Total" by default; null leaves the hole empty until a part is chosen', async () => {
  const screen = await renderPage(`
    import { PieChart } from '@liulidesign/charts/PieChart';
    const rows = [{ kind: 'Apps', gb: 21 }, { kind: 'Photos', gb: 9 }];
    export function render() {
      return <page>
        <PieChart rows={rows} nameField="kind" valueField="gb" label="Storage" size="sm" legendPosition="none" data-testid="plain" />
        <PieChart rows={rows} nameField="kind" valueField="gb" label="Storage" size="sm" legendPosition="none" totalLabel={null} data-testid="bare" />
      </page>;
    }
  `);
  const statuses = screen.queryAll(node => node.props.role === 'status').map(textOf);
  assert.deepEqual(statuses, ['Total30']);
});

test('a tap on a slice chooses it and a second tap clears it; a tap in the hole or past the rim chooses nothing; a vertical drag stays with the page', async () => {
  const screen = await renderExample('PieChart/PieChart', 'Spending');
  const plate = () => screen.getByTestId('spending-ring');
  assert.equal(plate().props.pointerAxis, 'x');
  // The ring is 176 pt square: the first slice, Rent at 51%, runs clockwise from the top.
  const tap = (x, y) => screen.pointer(plate(), { phase: 'up', x, y, width: 176, height: 176 });
  tap(118, 40);
  assert.equal(centre(screen), 'Rent$1,450');
  tap(118, 40);
  assert.equal(centre(screen), 'Total$2,860', 'the chosen slice tapped again clears the choice');
  tap(60, 40);
  assert.notEqual(centre(screen), 'Total$2,860', 'a slice left of the top is a later part');
  const later = centre(screen);
  tap(88, 88);
  assert.equal(centre(screen), later, 'the hole chooses nothing');
  tap(2, 2);
  assert.equal(centre(screen), later, 'nor does the corner past the rim');
});

test('Months: each slice is keyed by its part and drawn in half-turn arcs, so new data moves the same outlines', async () => {
  const screen = await renderExample('PieChart/PieChart', 'Months');
  const slices = () => screen.queryAll(node => node.tag === 'vector').flatMap(node => wire(node.props.vectorSource).paths).filter(path => /^(Rent|Food|Transport|Leisure|Savings)$/.test(path.key ?? ''));
  const before = slices();
  assert.deepEqual(before.map(path => path.key), ['Rent', 'Food', 'Transport', 'Leisure', 'Savings']);
  const shape = path => path.d.replace(/-?[\d.]+/g, '#');
  assert.ok(before.every(path => !/A# # # 1 /.test(path.d.replace(/-?[\d.]+/g, m => (m === '1' ? '1' : '#')))), 'no large-arc flag');
  screen.press(screen.getByTestId('month-sep'));
  const after = slices();
  assert.deepEqual(after.map(path => path.key), before.map(path => path.key), 'the same parts');
  assert.deepEqual(after.map(shape), before.map(shape), 'the same commands, so each outline can move');
  assert.notDeepEqual(after.map(path => path.d), before.map(path => path.d));
});
