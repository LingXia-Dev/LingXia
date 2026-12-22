import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample } from '../testing/harness.mjs';

const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));
const paths = screen => screen.queryAll(node => node.tag === 'vector' && node.props.vectorSource !== undefined).flatMap(node => wire(node.props.vectorSource).paths);
const items = screen => screen.queryAll(node => node.props.role === 'listitem').map(node => textOf(node));
const bars = d => (d.match(/M/g) ?? []).length;

test('Members: a starting amount and the end are totals; each change floats from the total before it', async () => {
  const screen = await renderExample('WaterfallChart/WaterfallChart', 'Members');
  const by = key => paths(screen).find(path => path.key === key);
  assert.equal(by('total').fill, 'chart-1');
  assert.equal(bars(by('total').d), 2);
  assert.equal(bars(by('up').d), 3);
  assert.equal(bars(by('down').d), 2);
  assert.deepEqual(items(screen), ['Start: 1,200', 'Jan: +140, total 1,340', 'Feb: -60, total 1,280', 'Mar: +210, total 1,490', 'Apr: -90, total 1,400', 'May: +180, total 1,580', 'Now: 1,580']);
  // A change floats from the total before it: Jan's bar rises from the top of Start's.
  const first = d => d.match(/M([\d.]+) ([\d.]+)H([\d.]+)V([\d.]+)/).slice(1).map(Number);
  const [, startTop] = first(by('total').d);
  const [, janTop, , janBottom] = first(by('up').d);
  assert.equal(janBottom, startTop);
  assert.ok(janTop < janBottom);
});

test('Profit: totals with no number show the total so far; the summary names the end and the largest rise and fall', async () => {
  const screen = await renderExample('WaterfallChart/WaterfallChart', 'Profit');
  assert.ok(items(screen).includes('Gross profit: $28.5K'));
  assert.ok(items(screen).includes('Net: $11K'));
  const summary = screen.queryAll(node => /^7 steps/.test(textOf(node)))[0];
  assert.match(textOf(summary), /^7 steps, ending at \$11K\..*The largest rise, \+\$2\.1K, is Other income\..*The largest fall, -\$19\.5K, is Cost of sales\.$/);
});

test('Profit: a tap chooses a step and reads its change and the total after it; the rest step back', async () => {
  const screen = await renderExample('WaterfallChart/WaterfallChart', 'Profit');
  screen.pointer(screen.getByTestId('profit-plot'), { phase: 'up', x: 160, y: 40, width: 280, height: 176 });
  assert.match(textOf(screen.queryAll(node => node.props.role === 'status')[0]), /^SalariesChange-\$12\.4KTotal\$8\.9K$/);
  assert.ok(paths(screen).some(path => path.key === 'up-back' && path.fill === 'success-mark/35'));
});
