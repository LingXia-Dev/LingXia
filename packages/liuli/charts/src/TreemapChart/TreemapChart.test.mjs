import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing';
import { renderExample, renderPage } from '../testing/harness.mjs';

const nameOf = node => node.props.ariaLabel ?? node.props['aria-label'] ?? '';
const laidOut = async (name, box = { width: 300, height: 200 }) => {
  const screen = await renderExample('TreemapChart/TreemapChart', name);
  screen.layout(screen.queryAll(node => node.props.onLayout !== undefined)[0], box);
  return screen;
};
const tiles = screen => screen.queryAll(node => (node.tag === 'button' || node.props.role === 'listitem') && nameOf(node));
const areaOf = node => node.props.width * node.props.height;

test('Sales: each tile as large as its amount, read with its share; together they fill the plot', async () => {
  const screen = await laidOut('Sales');
  const all = tiles(screen);
  assert.deepEqual(all.map(nameOf), [
    'Laptops: 420, 35%', 'Phones: 380, 31%', 'Tablets: 160, 13%', 'Monitors: 120, 10%', 'Headphones: 90, 7%', 'Cables: 40, 3%',
  ]);
  // A hairline gap round each tile; with it added back, areas follow amounts and sum to the plot.
  const full = all.map(node => (node.props.width + 2) * (node.props.height + 2));
  assert.ok(Math.abs(full.reduce((a, b) => a + b, 0) - 300 * 200) < 1);
  assert.ok(Math.abs(full[0] / full[5] - 420 / 40) < 0.01);
  assert.ok(all.every(node => node.props.insetLeft >= 0 && node.props.insetTop >= 0 && node.props.insetLeft + node.props.width <= 300 + 1e-6 && node.props.insetTop + node.props.height <= 200 + 1e-6));
});

test('Storage: tiles keep within their group, named once large enough', async () => {
  const screen = await laidOut('Storage', { width: 320, height: 240 });
  const groups = screen.queryAll(node => /^Media|Apps|Documents|System$/.test(textOf(node)) && node.tag === 'text').map(textOf);
  assert.deepEqual(groups.sort(), ['Apps', 'Documents', 'Media', 'System']);
  assert.ok(screen.queryAll(node => node.tag === 'text' && textOf(node) === '48.2 GB').length === 1);
  assert.equal(areaOf(tiles(screen).find(node => nameOf(node).startsWith('Notes'))) < 2000, true);
});

test('Storage: pressing a tile brings it forward and steps the rest back; again lets go', async () => {
  const screen = await laidOut('Storage', { width: 320, height: 240 });
  const fill = key => screen.getByTestId(`storage-tile-${key}`).props.background;
  screen.press(screen.getByTestId('storage-tile-Games'));
  assert.equal(fill('Games'), 'chart-2/45');
  assert.equal(fill('Photos'), 'chart-1/10');
  screen.press(screen.getByTestId('storage-tile-Games'));
  assert.equal(fill('Photos'), 'chart-1/25');
});

test('a group too small to draw its tiles keeps every tile in the list, read with its share', async () => {
  const screen = await renderPage(`
    import { TreemapChart } from '@liulidesign/charts/TreemapChart';
    const rows = [{ k: 'Big', g: 'A', v: 100000 }, { k: 'Tiny one', g: 'B', v: 1 }, { k: 'Tiny two', g: 'B', v: 1 }];
    export function render() { return <page><TreemapChart rows={rows} x="k" y="v" groupField="g" label="Parts" data-testid="t" /></page>; }`);
  assert.deepEqual(tiles(screen).map(nameOf), ['Big: 100,000, 100%', 'Tiny one: 1, 0%', 'Tiny two: 1, 0%'], 'read before the plot is measured');
  screen.layout(screen.queryAll(node => node.props.onLayout !== undefined)[0], { width: 300, height: 200 });
  const shown = tiles(screen);
  assert.deepEqual(shown.map(nameOf), ['Big: 100,000, 100%', 'Tiny one: 1, 0%', 'Tiny two: 1, 0%']);
  assert.ok(shown.every(node => node.props.insetLeft >= 0 && node.props.insetLeft <= 300 && node.props.insetTop >= 0 && node.props.insetTop <= 200), 'each inside the plot');
});
