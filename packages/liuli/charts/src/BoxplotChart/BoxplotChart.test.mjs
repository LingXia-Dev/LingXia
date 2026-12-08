import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample } from '../testing/harness.mjs';

const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));
const paths = screen => screen.queryAll(node => node.tag === 'vector' && node.props.vectorSource !== undefined).flatMap(node => wire(node.props.vectorSource).paths);
const items = screen => screen.queryAll(node => node.props.role === 'listitem').map(node => textOf(node));

test('Delivery: quartiles between neighbouring values, whiskers within one and a half boxes, the rest outliers', async () => {
  const screen = await renderExample('BoxplotChart/BoxplotChart', 'Delivery');
  assert.deepEqual(items(screen), [
    // 2 3 3 3 4 4 4 5 5 6 9: quartiles 3, 4, 5; 9 lies past 5 + 1.5 × 2.
    'Courier A: median 4, middle half 3–5, range 2–6, 1 outlier',
    'Courier B: median 2, middle half 2–3, range 1–4',
    'Courier C: median 6, middle half 5–7.75, range 3–10',
  ]);
  assert.equal((paths(screen).find(path => path.key === 'outliers').d.match(/M/g) ?? []).length, 1);
  assert.equal(paths(screen).find(path => path.key === 'boxes').fill, 'chart-3/18');
});

test('Delivery: the summary names the highest and lowest median', async () => {
  const screen = await renderExample('BoxplotChart/BoxplotChart', 'Delivery');
  assert.ok(screen.queryAll(node => textOf(node) === '3 groups. The highest median, 6, is Courier C; the lowest, 2, is Courier B.').length > 0);
});

test('Latency: a tap chooses a group and reads its median, middle half and range; the rest step back', async () => {
  const screen = await renderExample('BoxplotChart/BoxplotChart', 'Latency');
  screen.pointer(screen.getByTestId('latency-plot'), { phase: 'up', x: 110, y: 50, width: 280, height: 176 });
  assert.match(textOf(screen.queryAll(node => node.props.role === 'status')[0]), /^CheckoutMedian\d+ msMiddle half\d+ ms–\d+ msRange\d+ ms–\d+ ms$/);
  assert.equal(paths(screen).find(path => path.key === 'boxes-back').fill, 'chart-1/7');
});
