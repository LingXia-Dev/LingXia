import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample, renderPage } from '../testing/harness.mjs';

const nameOf = node => node.props.ariaLabel ?? node.props['aria-label'] ?? '';
const stages = screen => screen.queryAll(node => node.tag === 'button' || node.props.role === 'listitem').filter(node => nameOf(node));

test('Checkout: each stage is read with its count, its share of the stage before and of the first', async () => {
  const screen = await renderExample('FunnelChart/FunnelChart', 'Checkout');
  assert.deepEqual(stages(screen).map(nameOf), [
    'Viewed a product: 12,400',
    'Added to cart: 4,300, 35% of the stage before',
    'Started checkout: 2,600, 60% of the stage before, 21% of the first',
    'Paid: 1,900, 73% of the stage before, 15% of the first',
  ]);
});

test('Checkout: the summary gives the share that reaches the end and the largest drop', async () => {
  const screen = await renderExample('FunnelChart/FunnelChart', 'Checkout');
  const summary = screen.queryAll(node => /^4 stages/.test(nameOf(node)) || /^4 stages/.test(textOf(node)))[0];
  assert.match(nameOf(summary) || textOf(summary), /^4 stages from Viewed a product to Paid; 15% of Viewed a product reach Paid\..*The largest drop, 65%, comes after Viewed a product\.$/);
});

test('Checkout: pressing a stage steps the others back; pressing it again lets go', async () => {
  const screen = await renderExample('FunnelChart/FunnelChart', 'Checkout');
  const fills = () => screen.queryAll(node => node.props.widthPercent !== undefined && node.props.background !== undefined).map(node => node.props.background);
  screen.press(screen.getByTestId('checkout-stage-Paid'));
  assert.deepEqual(fills(), ['chart-1/30', 'chart-1/30', 'chart-1/30', 'chart-1']);
  screen.press(screen.getByTestId('checkout-stage-Paid'));
  assert.deepEqual(fills(), ['chart-1', 'chart-1', 'chart-1', 'chart-1']);
});

const funnel = rows => renderPage(`
  import { FunnelChart } from '@liulidesign/charts/FunnelChart';
  export function render() { return <page><FunnelChart label="Steps" rows={${rows}} x="k" y="v" data-testid="f" /></page>; }`);
const summaryOf = screen => { const node = screen.queryAll(each => /^\d+ stages/.test(nameOf(each)) || /^\d+ stages/.test(textOf(each))).at(-1); return nameOf(node) || textOf(node); };

test('a funnel where no stage falls names no largest drop', async () => {
  const screen = await funnel('[{ k: "A", v: 100 }, { k: "B", v: 100 }, { k: "C", v: 120 }]');
  assert.match(summaryOf(screen), /^3 stages from A to C; 120% of A reach C\./);
  assert.doesNotMatch(summaryOf(screen), /drop/);
});

test('a missing stage keeps its place as a gap: read by name, no bar, and no share spans it', async () => {
  const screen = await funnel('[{ k: "A", v: 100 }, { k: "B", v: NaN }, { k: "C", v: 40 }, { k: "D", v: 30 }]');
  assert.deepEqual(stages(screen).map(nameOf), ['A: 100', 'B', 'C: 40, 40% of the first', 'D: 30, 75% of the stage before, 30% of the first']);
  const bars = screen.queryAll(node => node.props.widthPercent !== undefined && node.props.background !== undefined);
  assert.equal(bars.length, 3, 'the gap draws no bar');
  assert.match(summaryOf(screen), /^4 stages from A to D; 30% of A reach D\..*The largest drop, 25%, comes after C\.$/);
});
