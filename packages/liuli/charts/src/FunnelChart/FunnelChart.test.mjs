import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing';
import { renderExample } from '../testing/harness.mjs';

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
