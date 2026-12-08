import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample } from '../testing/harness.mjs';

const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));
const paths = screen => screen.queryAll(node => node.tag === 'vector' && node.props.vectorSource !== undefined).flatMap(node => wire(node.props.vectorSource).paths);
const items = screen => screen.queryAll(node => node.props.role === 'listitem' && /: /.test(textOf(node))).map(node => textOf(node));
const count = d => (d.match(/M/g) ?? []).length;

test('Prices: rising candles green and falling red, every period in one or the other; each is read with its four prices and volume', async () => {
  const screen = await renderExample('CandlestickChart/CandlestickChart', 'Prices');
  const [up, down] = [paths(screen).find(path => path.key === 'up-bodies'), paths(screen).find(path => path.key === 'down-bodies')];
  assert.equal(up.fill, 'success-mark');
  assert.equal(down.fill, 'danger-mark');
  assert.equal(count(up.d) + count(down.d), 20);
  assert.equal(count(paths(screen).find(path => path.key === 'volume').d), 20);
  assert.match(items(screen)[0], /^1 Jun: open \$[\d.]+, high \$[\d.]+, low \$[\d.]+, close \$[\d.]+, volume [\d.]+M$/);
});

test('Prices: a tap chooses a day and reads its open, high, low and close; again lets it go', async () => {
  const screen = await renderExample('CandlestickChart/CandlestickChart', 'Prices');
  const tap = x => screen.pointer(screen.getByTestId('prices-plot'), { phase: 'up', x, y: 80, width: 300, height: 176 });
  tap(5);
  assert.match(textOf(screen.queryAll(node => node.props.role === 'status')[0]), /^1 JunOpen\$[\d.]+High\$[\d.]+Low\$[\d.]+Close\$[\d.]+$/);
  assert.ok(paths(screen).some(path => path.key === 'chosen'));
  tap(5);
  assert.equal(paths(screen).some(path => path.key === 'chosen'), false);
});

test('RedUp: rising candles take the red mark colour', async () => {
  const screen = await renderExample('CandlestickChart/CandlestickChart', 'RedUp');
  assert.equal(paths(screen).find(path => path.key === 'up-bodies').fill, 'danger-mark');
  assert.equal(paths(screen).find(path => path.key === 'down-bodies').fill, 'success-mark');
});
