import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample } from '../testing/harness.mjs';

const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));
const paths = screen => screen.queryAll(node => node.tag === 'vector' && node.props.vectorSource !== undefined).flatMap(node => wire(node.props.vectorSource).paths);
const items = screen => screen.queryAll(node => node.props.role === 'listitem').map(node => textOf(node));
const end = d => d.match(/([\d.]+) ([\d.]+)$/).slice(1).map(Number);

test('Score: the value arc ends at its share of the half dial, over three ranges, with a target tick; read with its target', async () => {
  const screen = await renderExample('GaugeChart/GaugeChart', 'Score');
  const by = key => paths(screen).find(path => path.key === key);
  // 72 of 100: past the top of the dial (x 50), at angle π + 0.72π round (50, 46), radius 38.
  const [x, y] = end(by('value').d);
  assert.ok(Math.abs(x - (50 + 38 * Math.cos(Math.PI * 1.72))) < 0.02);
  assert.ok(Math.abs(y - (46 + 38 * Math.sin(Math.PI * 1.72))) < 0.02);
  assert.deepEqual(['range-0', 'range-1', 'range-2'].map(key => by(key).stroke), ['text-muted/19', 'text-muted/29', 'text-muted/40']);
  assert.ok(by('target'));
  assert.deepEqual(items(screen), ['Health score: 72 of 100, target 80']);
});

test('Rings: each measure on its own scale, inner rings smaller; the summary reads all three', async () => {
  const screen = await renderExample('GaugeChart/GaugeChart', 'Rings');
  const radius = key => Number(paths(screen).find(path => path.key === key).d.match(/A([\d.]+)/)[1]);
  assert.ok(radius('Move-track') > radius('Exercise-track') && radius('Exercise-track') > radius('Stand-track'));
  assert.deepEqual(items(screen), ['Move: 420 of 500', 'Exercise: 24 of 30', 'Stand: 9 of 12']);
  assert.ok(screen.queryAll(node => /^Move: 420 of 500\..*Exercise: 24 of 30\..*Stand: 9 of 12\.$/.test(textOf(node))).length > 0);
});

test('Bullets: each bar as wide as its share of the scale, its target at its place', async () => {
  const screen = await renderExample('GaugeChart/GaugeChart', 'Bullets');
  const widths = screen.queryAll(node => node.props.widthPercent !== undefined && /^chart-/.test(node.props.background ?? '')).map(node => Math.round(node.props.widthPercent));
  assert.deepEqual(widths, [61, 80, 32]);
  assert.deepEqual(items(screen), ['North: $182K of $300K, target $200K', 'South: $241K of $300K, target $220K', 'West: $96K of $300K, target $150K']);
});
