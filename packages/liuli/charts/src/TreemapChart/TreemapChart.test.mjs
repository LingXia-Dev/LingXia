import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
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
  const edge = key => screen.getByTestId(`storage-tile-${key}`).props.borderColor;
  assert.deepEqual([fill('Games'), edge('Games')], ['chart-2/45', 'chart-2']);
  assert.deepEqual([fill('Photos'), edge('Photos')], ['chart-1/10', 'chart-1/30']);
  screen.press(screen.getByTestId('storage-tile-Games'));
  assert.deepEqual([fill('Photos'), edge('Photos')], ['chart-1/25', 'chart-1'], 'every tile is outlined in its full color');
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

test('a caption shows only while it is drawn whole: cut, or taller than its tile at a larger text size, it is hidden', async () => {
  const screen = await laidOut('Sales');
  const caption = text => screen.queryAll(node => node.tag === 'text' && textOf(node) === text)[0];
  const shown = () => screen.queryAll(node => node.tag === 'text' && /^(Laptops|Phones|Tablets|Monitors|Headphones|Cables)$/.test(textOf(node)) && node.props.opacity !== 0).map(textOf).sort();
  // Before the captions are laid out, an estimate from their length.
  assert.deepEqual(shown(), ['Cables', 'Laptops', 'Phones', 'Tablets']);
  const tall = node => node.props.height;
  screen.layout(caption('Laptops'), { width: 60, height: 16, truncated: true });
  assert.deepEqual(shown(), ['Cables', 'Phones', 'Tablets']);
  screen.layout(caption('Laptops'), { width: 60, height: 16, truncated: false });
  assert.ok(shown().includes('Laptops'));
  // A line taller than what the tile has under its padding.
  const cables = screen.queryAll(node => node.props['aria-label']?.startsWith('Cables') || node.props.ariaLabel?.startsWith('Cables'))[0];
  screen.layout(caption('Cables'), { width: 30, height: tall(cables), truncated: false });
  assert.ok(!shown().includes('Cables'));
  // Its amount goes with it.
  assert.equal(caption('40').props.opacity, 0);
});
