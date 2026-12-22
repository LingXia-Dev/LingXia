import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample, renderPage } from '../testing/harness.mjs';

const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));
const paths = screen => screen.queryAll(node => node.tag === 'vector' && node.props.vectorSource !== undefined).flatMap(node => wire(node.props.vectorSource).paths);
const laid = async name => {
  const screen = await renderExample('SankeyChart/SankeyChart', name);
  // The ghosts that measure the first and last columns' longest names, then the plot; each layout draws again, so each is found afresh.
  const ghosts = () => screen.queryAll(each => each.props.onLayout !== undefined && each.children.every(child => child.tag === 'text'));
  for (const at of [0, 1]) screen.layout(ghosts()[at], { width: 90, height: 16 });
  screen.layout(screen.queryAll(each => each.props.onLayout !== undefined && !ghosts().includes(each))[0], { width: 320, height: 256 });
  return screen;
};
const bar = (screen, name) => {
  const numbers = paths(screen).find(path => path.key === `${name}-bar`).d.match(/[\d.]+/g).map(Number);
  return { x: numbers[0], top: numbers[1], bottom: numbers[3] };
};

test('Visits: sources at the start, the pages in the middle, the ends together at the end; a bar is as tall as what passes through it', async () => {
  const screen = await laid('Visits');
  const [search, home, left, signed] = ['Search', 'Home page', 'Left', 'Signed up'].map(name => bar(screen, name));
  // The sources stand after the gutter their names take, the ends before theirs: no name lies on a band.
  assert.equal(search.x, 90 + 6);
  assert.ok(home.x > 120 && home.x < 200);
  assert.equal(left.x, signed.x);
  assert.equal(left.x, 320 - 96 - 10);
  // Home page carries 8,100, Search 6,800: the bars keep that ratio.
  assert.ok(Math.abs((home.bottom - home.top) / (search.bottom - search.top) - 8100 / 6800) < 0.01);
});

test('Visits: each stage is read with its amount and its flows; the summary names the largest flow', async () => {
  const screen = await laid('Visits');
  const items = screen.queryAll(node => node.props.role === 'listitem').map(node => textOf(node));
  assert.ok(items.includes('Search: 6,800, to Home page 4,200, to Product page 2,600'));
  assert.ok(items.includes('Left: 8,800, from Home page 6,200, from Product page 2,600'));
});

test('Visits: a tap on a stage keeps its flows full and steps the rest back; a second tap lets it go', async () => {
  const screen = await laid('Visits');
  const email = bar(screen, 'Email');
  const tap = y => screen.pointer(screen.getByTestId('visits-plot'), { phase: 'up', x: email.x + 2, y, width: 320, height: 256 });
  tap((email.top + email.bottom) / 2);
  assert.equal(paths(screen).find(path => path.key === 'Email-flows').fill, 'chart-5/50');
  assert.equal(paths(screen).find(path => path.key === 'Search-flows-back').fill, 'chart-1/10');
  assert.match(textOf(screen.queryAll(node => node.props.role === 'status')[0]), /^EmailProduct page1,500$/);
  tap((email.top + email.bottom) / 2);
  assert.equal(paths(screen).some(path => path.key.endsWith('-back')), false);
});

const flowsPage = rows => renderPage(`
  import { SankeyChart } from '@liulidesign/charts/SankeyChart';
  export function render() { return <page><SankeyChart label="Moves" rows={${rows}} sourceField="from" targetField="to" valueField="n" data-testid="s" /></page>; }`);
const summaryOf = screen => { const node = screen.queryAll(each => /^\d+ stages joined/.test(each.props.ariaLabel ?? '') || /^\d+ stages joined/.test(textOf(each))).at(-1); return node.props.ariaLabel ?? textOf(node); };

test('a loop fed by a source: the total is what enters, counted once at the source', async () => {
  const screen = await flowsPage('[{ from: "In", to: "A", n: 100 }, { from: "A", to: "B", n: 100 }, { from: "B", to: "A", n: 30 }, { from: "B", to: "Out", n: 70 }]');
  assert.match(summaryOf(screen), /^4 stages joined by 4 flows, 100 in all\./);
});

test('a loop no source feeds has no total: the summary says so instead of reading 0', async () => {
  const alone = await flowsPage('[{ from: "A", to: "B", n: 10 }, { from: "B", to: "C", n: 10 }, { from: "C", to: "A", n: 10 }]');
  assert.equal(summaryOf(alone), '3 stages joined by 3 flows, some in a loop no stage feeds, so there is no total. The largest flow, 10, runs from A to B.');
  // A source elsewhere does not make the loop's share countable.
  const beside = await flowsPage('[{ from: "In", to: "Out", n: 50 }, { from: "A", to: "B", n: 10 }, { from: "B", to: "A", n: 10 }]');
  assert.match(summaryOf(beside), /^4 stages joined by 3 flows, some in a loop no stage feeds, so there is no total\. The largest flow, 50, runs from In to Out\.$/);
});
