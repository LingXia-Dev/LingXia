import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample } from '../testing/harness.mjs';

const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));
const paths = (screen, id) => wire(screen.getByTestId(`${id}-cells`).props.vectorSource).paths;
const squares = d => (d.match(/M/g) ?? []).length - (d === 'M0 0' ? 1 : 0);
const cells = screen => screen.queryAll(node => node.props.role === 'listitem').map(node => textOf(node));

test('Hours: every cell falls in one of five shades, the darkest holding the peak; each is read by its row and column', async () => {
  const screen = await renderExample('Heatmap/Heatmap', 'Hours');
  const steps = paths(screen, 'hours').filter(path => path.key.startsWith('step-'));
  assert.deepEqual(steps.map(path => path.fill), ['chart-1/18', 'chart-1/39', 'chart-1/59', 'chart-1/80', 'chart-1']);
  assert.equal(steps.reduce((sum, path) => sum + squares(path.d), 0), 63);
  assert.equal(cells(screen).length, 63);
  assert.match(cells(screen)[0], /^Mon, 6: \d+$/);
  const peak = Math.max(...cells(screen).map(words => Number(words.split(': ')[1])));
  assert.ok(cells(screen).some(words => words.endsWith(`: ${peak}`)));
  assert.ok(squares(steps[4].d) >= 1);
});

test('Hours: a tap on a cell chooses it and reads its number; again lets it go', async () => {
  const screen = await renderExample('Heatmap/Heatmap', 'Hours');
  const tap = (x, y) => screen.pointer(screen.getByTestId('hours-cells'), { phase: 'up', x, y, width: 270, height: 210 });
  tap(5, 5);
  assert.match(textOf(screen.queryAll(node => node.props.role === 'status')[0]), /^Mon, 6.*\d/);
  assert.equal(paths(screen, 'hours').some(path => path.key === 'chosen'), true);
  assert.equal(screen.getByTestId('hours-cell-6|Mon').props.ariaPressed, 1);
  tap(5, 5);
  assert.equal(paths(screen, 'hours').some(path => path.key === 'chosen'), false);
});

test('Calendar: a column per week from Monday, months named over the week they start; the summary reads the range', async () => {
  const screen = await renderExample('Heatmap/Heatmap', 'Calendar');
  const [, , width] = screen.getByTestId('days-cells').props.viewBox ?? wire(screen.getByTestId('days-cells').props.vectorSource).viewBox;
  // 2026-02-11 is a Wednesday, so 140 days span 21 Monday weeks.
  assert.equal(width, 210);
  assert.equal(cells(screen).length, 140);
  assert.match(cells(screen)[0], /Feb 11, 2026: 0/);
  const names = screen.queryAll(node => node.tag === 'text' && /^(Feb|Mar|Apr|May|Jun)$/.test(textOf(node))).map(node => textOf(node));
  assert.deepEqual(names, ['Feb', 'Mar', 'Apr', 'May', 'Jun']);
});
