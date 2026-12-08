import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample } from '../testing/harness.mjs';

const items = screen => screen.queryAll(node => node.props.role === 'listitem');
// The step in progress is marked current, which a reader says after its name: written here as "(current step)".
const spoken = node => (node.props.ariaCurrent === 'step' ? `${node.props.ariaLabel} (current step)` : node.props.ariaLabel);
const names = screen => items(screen).map(item => (item.props.ariaLabel === undefined ? spoken(item.children[0]) : spoken(item)));

test('Checkout: a named list; each step is read with its state, the one in progress marked current; a finished one is a button that goes back', async () => {
  const screen = await renderExample('Stepper/Stepper', 'Checkout');
  const list = screen.getByTestId('checkout');
  assert.deepEqual([list.props.role, list.props.ariaLabel], ['list', 'Checkout steps']);
  assert.deepEqual(names(screen), ['Cart, Done', 'Address (current step)', 'Payment, Not started', 'Review, Not started']);
  assert.equal(screen.getByTestId('checkout-cart').tag, 'button');
  assert.notEqual(screen.getByTestId('checkout-address').tag, 'button', 'only finished steps go back');
  const marker = id => screen.getByTestId(`checkout-${id}`).children[0].children[0];
  assert.deepEqual([marker('cart').props.background, marker('cart').children[0].tag], ['accent-solid', 'vector'], 'a tick on the finished step');
  assert.deepEqual([textOf(marker('address')), marker('address').children[0].props.color], ['2', 'accent']);
  assert.ok(marker('cart').props.ariaHidden && marker('payment').props.ariaHidden, 'the markers are not read');
  const line = id => screen.getByTestId(`checkout-${id}`).children[0].children[1];
  assert.deepEqual([line('cart').props.background, line('address').props.background, line('review')], ['accent-solid', 'line', undefined], 'the line is filled behind, quiet ahead, absent after the last');
});

test('Checkout: moving on ticks the step left behind; going back makes the later ones not started again', async () => {
  const screen = await renderExample('Stepper/Stepper', 'Checkout');
  screen.press(screen.getByTestId('continue'));
  screen.press(screen.getByTestId('continue'));
  assert.deepEqual(names(screen), ['Cart, Done', 'Address, Done', 'Payment, Done', 'Review (current step)']);
  screen.press(screen.getByTestId('continue'));
  assert.deepEqual(names(screen).at(-1), 'Review, Done', 'past the last step every step is ticked');
  screen.press(screen.getByTestId('checkout-address'));
  assert.deepEqual(names(screen), ['Cart, Done', 'Address (current step)', 'Payment, Not started', 'Review, Not started']);
});

test('Across: horizontal steps share the row, the last taking only its own width, with lines between the markers', async () => {
  const screen = await renderExample('Stepper/Stepper', 'Across');
  assert.equal(screen.getByTestId('across').props.flexDirection, 'row');
  assert.deepEqual(items(screen).map(item => item.props.grow ?? 0), [1, 1, 0]);
  assert.deepEqual(names(screen), ['Account, Done', 'Profile (current step)', 'Done, Not started']);
  assert.equal(screen.queryAll(node => node.text === 'Where to deliver').length, 0);
});

test('NeedsAttention: a step with a problem is read as needing attention under a danger mark; a disabled finished step does not go back', async () => {
  const screen = await renderExample('Stepper/Stepper', 'NeedsAttention');
  assert.deepEqual(names(screen), ['Cart, Done', 'Address, Done', 'Payment, Needs attention', 'Review (current step)']);
  assert.equal(screen.getByTestId('attention-cart').tag, 'button');
  assert.notEqual(screen.getByTestId('attention-address').tag, 'button', 'a disabled step stays put');
  const marker = screen.getByTestId('attention-payment').children[0].children[0];
  assert.deepEqual([marker.props.background, marker.children[0].tag], ['danger-solid', 'vector']);
  const line = screen.getByTestId('attention-payment').children[0].children[1];
  assert.equal(line.props.background, 'accent-solid', 'its line still says how far the task got');
});

test('Setup: an optional step says so under its label and in its name; a step with end content keeps its name and its going back', async () => {
  const screen = await renderExample('Stepper/Stepper', 'Setup');
  screen.getByText('Optional');
  const named = screen.queryAll(node => typeof node.props.ariaLabel === 'string' && /, (Done|Not started)$|^Connect/.test(node.props.ariaLabel)).map(spoken);
  assert.deepEqual(named, ['Create the account, Done', 'Connect a bank (current step)', 'Invite the team, Optional, Not started', 'Send a first invoice, Not started']);
  assert.equal(screen.getByTestId('setup-account').tag, 'button');
  assert.ok(!screen.getByTestId('setup-account').children.some(node => textOf(node) === '1 min'), 'the estimate is beside the button, not inside its name');
  screen.press(screen.getByTestId('setup-account'));
  assert.equal(spoken(screen.getByTestId('setup-account')), 'Create the account (current step)');
});

test('Narrow: four steps in less than four short labels need become one line, the step in progress and how far along', async () => {
  const screen = await renderExample('Stepper/Stepper', 'Narrow');
  assert.equal(screen.getByTestId('narrow').props.role, 'list', 'unmeasured, the steps are laid out in full');
  screen.layout(screen.getByTestId('narrow'), { width: 320, height: 40 });
  const stepper = () => screen.getByTestId('narrow');
  assert.equal(spoken(stepper()), 'Checkout steps, 2 of 4, Delivery address (current step)');
  screen.getByText('2 / 4');
  screen.press(screen.getByTestId('narrow-continue'));
  assert.equal(spoken(stepper()), 'Checkout steps, 3 of 4, Gift wrap, Optional (current step)');
  screen.press(screen.getByTestId('narrow-continue'));
  screen.press(screen.getByTestId('narrow-continue'));
  assert.equal(spoken(stepper()), 'Checkout steps, 4 of 4, Payment, Done', 'past the last step the last stays named, done, and is not current');
  screen.layout(stepper(), { width: 420, height: 40 });
  assert.equal(stepper().props.role, 'list', 'with room for each label, the steps come back');
});
