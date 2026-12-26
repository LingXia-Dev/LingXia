import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample } from '../testing/harness.mjs';

const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));
const paths = screen => wire(screen.queryAll(node => node.tag === 'vector' && node.props.vectorSource !== undefined)
  .map(node => wire(node.props.vectorSource)).find(source => source.paths.some(path => path.key.startsWith('g')))).paths;
const dots = d => (d.match(/M/g) ?? []).length;
// The points' reading, not the legend's entries.
const items = screen => screen.queryAll(node => node.props.role === 'listitem' && /: /.test(textOf(node)));

test('Groups: one path per group holds its points; each is read by name and numbers; the summary reads the ranges and the lean', async () => {
  const screen = await renderExample('ScatterChart/ScatterChart', 'Groups');
  const groups = paths(screen).filter(path => /^g\d$/.test(path.key));
  assert.deepEqual(groups.map(path => [path.stroke, dots(path.d)]), [['chart-1', 12], ['chart-2', 12], ['chart-3', 12]]);
  assert.equal(items(screen).length, 36);
  assert.match(textOf(items(screen)[0]), /^p1: Height \(cm\) \d+, Weight \(kg\) \d+, Rowers$/);
  const summary = screen.queryAll(node => /36 points\. Height \(cm\) from \d+ to \d+, Weight \(kg\) from \d+ to \d+\. Weight \(kg\) tends to rise with Height \(cm\)\./.test(textOf(node)));
  assert.ok(summary.length > 0);
});

test('Groups: a tap near a point chooses it and reads it out; a tap on empty space lets it go', async () => {
  const screen = await renderExample('ScatterChart/ScatterChart', 'Groups');
  const first = paths(screen).find(path => path.key === 'g0').d.match(/^M([\d.]+) ([\d.]+)/);
  const [px, py] = [Number(first[1]) * 3, Number(first[2]) * 1.76];
  screen.pointer(screen.getByTestId('people-plot'), { phase: 'up', x: px + 2, y: py + 2, width: 300, height: 176 });
  assert.match(textOf(screen.queryAll(node => node.props.role === 'status')[0]), /^p1.*Height \(cm\).*Weight \(kg\)/);
  assert.ok(paths(screen).some(path => path.key === 'ring'));
  screen.pointer(screen.getByTestId('people-plot'), { phase: 'up', x: 1, y: 1, width: 300, height: 176 });
  assert.equal(paths(screen).some(path => path.key === 'ring'), false);
});

test('Groups: hiding a group in the legend drops its points from the drawing and the reading, but keeps the scales', async () => {
  const screen = await renderExample('ScatterChart/ScatterChart', 'Groups');
  const ticks = () => screen.queryAll(node => node.tag === 'text' && /^\d+$/.test(textOf(node))).map(node => textOf(node)).join(',');
  const before = ticks();
  screen.press(screen.getByTestId('people-legend-Runners'));
  assert.equal(paths(screen).filter(path => /^g\d$/.test(path.key)).length, 2);
  assert.equal(items(screen).length, 24);
  assert.equal(ticks(), before);
});

test('Bubbles: sizes fall into steps by the square root, the largest city the widest; the income scale is compact', async () => {
  const screen = await renderExample('ScatterChart/ScatterChart', 'Bubbles');
  const bubbles = paths(screen).filter(path => path.key.startsWith('g'));
  const widths = bubbles.map(path => [path.strokeWidth, dots(path.d)]);
  assert.deepEqual(widths.map(([width]) => width), widths.map(([width]) => width).toSorted((a, b) => b - a), 'a smaller bubble lies over a larger one');
  assert.deepEqual(widths.reduce((sum, [, count]) => sum + count, 0), 7);
  assert.equal(Math.max(...widths.map(([width]) => width)), 34);
  // Riverton (1.9M) and Westgate (1.3M, √0.68 of it) share the top step; Hillcrest and Eastfield, under a fifth of its root, the second.
  assert.equal(dots(bubbles.find(path => path.strokeWidth === 34).d), 2);
  assert.equal(dots(bubbles.find(path => path.strokeWidth === 13).d), 2);
  assert.ok(screen.queryAll(node => node.tag === 'text' && /^\d+K$/.test(textOf(node))).length >= 2);
  assert.match(textOf(items(screen).find(node => textOf(node).startsWith('Riverton'))), /^Riverton: People per km² 6,100, Median income 68,000, 1,900,000$/);
});

const texts = screen => screen.queryAll(node => node.tag === 'text').map(node => textOf(node));

test('LogScale: x is marked at powers of ten, each power taking the same room', async () => {
  const screen = await renderExample('ScatterChart/ScatterChart', 'LogScale');
  // Eight powers: every second is written so they do not crowd; each still has its line.
  const written = screen.queryAll(node => node.tag === 'text' && typeof node.props.insetLeft === 'string');
  assert.deepEqual(written.map(textOf), ['0.01', '1', '100', '10K']);
  const placed = written.slice(0, 3).map(node => parseFloat(node.props.insetLeft));
  assert.equal(placed.length, 3);
  assert.ok(Math.abs((placed[1] - placed[0]) - (placed[2] - placed[1])) < 0.01);
});

test('TimeScale: x as instants, marked at midnight on each day in the page\'s zone, and read out as dates', async () => {
  const screen = await renderExample('ScatterChart/ScatterChart', 'TimeScale');
  for (const tick of ['Mar 2', 'Mar 3', 'Mar 4']) assert.ok(texts(screen).includes(tick), tick);
  assert.ok(screen.queryAll(node => node.props.role === 'listitem' && /Mar 1, 2026/.test(textOf(node))).length > 0);
});
