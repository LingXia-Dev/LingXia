import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { described, renderExample, renderPage } from '../testing/harness.mjs';

const value = (screen, id) => screen.getByTestId(id).props.inputValue;
const enabled = node => node.props.onClick !== undefined;

test('Guests: a number editor named by its label; the steppers are named buttons that move one step and stop at the ends', async () => {
  const screen = await renderExample('NumberInput/NumberInput', 'Guests');
  const field = screen.getByTestId('guests');
  assert.equal(field.tag, 'input');
  assert.equal(field.props.ariaLabel, 'Guests');
  assert.equal(field.props.fontVariantNumeric, 'tabular-nums');
  assert.deepEqual(described(screen, field), ['Up to 12 at one table.']);
  assert.equal(value(screen, 'guests'), '2');
  const [less, more] = ['guests-decrement', 'guests-increment'].map(id => () => screen.getByTestId(id));
  assert.deepEqual([less().props.ariaLabel, more().props.ariaLabel], ['Fewer guests', 'More guests']);
  assert.deepEqual([less().props.width, more().props.width], [40, 40]);
  screen.press(more());
  assert.equal(value(screen, 'guests'), '3');
  screen.press(less());
  screen.press(less());
  assert.equal(value(screen, 'guests'), '1');
  assert.equal(enabled(less()), false, 'at the minimum the minus stepper is disabled');
  for (let press = 0; press < 11; press += 1) screen.press(more());
  assert.equal(value(screen, 'guests'), '12');
  assert.equal(enabled(more()), false);
});

test('typing: the field keeps the text while it is on its way to a number, and carries a number or null', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { NumberInput } from '@liulidesign/core/NumberInput';
    export function render() {
      const n = useLocal<number | null>(null);
      return <page><NumberInput label="Amount" bind={n} decrementLabel="Less" incrementLabel="More" data-testid="n" /><text data-testid="out">{JSON.stringify(n.value)}</text></page>;
    }
  `);
  const out = () => textOf(screen.getByTestId('out'));
  const type = text => screen.type(screen.getByTestId('n'), text);
  assert.equal(out(), 'null');
  type('-');
  assert.deepEqual([value(screen, 'n'), out()], ['-', 'null'], 'a lone minus is kept, and is not a number yet');
  type('-4');
  assert.deepEqual([value(screen, 'n'), out()], ['-4', '-4']);
  type('-4.');
  assert.deepEqual([value(screen, 'n'), out()], ['-4.', '-4'], 'the point on the way to a decimal is kept');
  type('-4.5');
  assert.equal(out(), '-4.5');
  screen.press(screen.getByTestId('n-increment'));
  assert.deepEqual([value(screen, 'n'), out()], ['-3.5', '-3.5'], 'a stepper replaces what was typed');
  type('');
  assert.deepEqual([value(screen, 'n'), out()], ['', 'null']);
  screen.press(screen.getByTestId('n-increment'));
  assert.equal(out(), '0', 'from empty, a stepper starts at zero when there is no minimum');
});

test('Weight: steps of a tenth stay exact, and the unit is read with the description', async () => {
  const screen = await renderExample('NumberInput/NumberInput', 'Weight');
  for (let press = 0; press < 3; press += 1) screen.press(screen.getByTestId('weight-increment'));
  assert.equal(value(screen, 'weight'), '71.8', 'no 71.80000000000001');
  assert.equal(screen.getByTestId('weight').props.ariaValueText, '71.8 kg', 'the unit is read with the value');
  assert.equal(textOf(screen.getByTestId('weight').parent).includes('kg'), true);
});

test('Price: no steppers, a currency sign before the number, and the optional word read first', async () => {
  const screen = await renderExample('NumberInput/NumberInput', 'Price');
  assert.equal(screen.queryAll(node => node.tag === 'button').length, 0);
  assert.deepEqual(described(screen, screen.getByTestId('price')), ['$', 'optional']);
  assert.equal(screen.getByTestId('price').props.placeholder, '0.00');
});

test('states: the sizes; an error marks the edge and is read; disabled turns off the editor and both steppers', async () => {
  const sizes = await renderExample('NumberInput/NumberInput', 'Sizes');
  assert.deepEqual([sizes.getByTestId('small').parent.props.minHeight, sizes.getByTestId('large').parent.props.minHeight], [32, 48]);
  assert.deepEqual([sizes.getByTestId('small-increment').props.width, sizes.getByTestId('large-increment').props.width], [32, 48]);
  const invalid = await renderExample('NumberInput/NumberInput', 'StateInvalid');
  assert.equal(invalid.getByTestId('invalid').parent.props.borderColor, 'danger');
  assert.deepEqual(described(invalid, invalid.getByTestId('invalid')), ['Only 9 left in stock.']);
  const disabled = await renderExample('NumberInput/NumberInput', 'StateDisabled');
  assert.equal(disabled.getByTestId('disabled').props.enabled, 0);
  assert.deepEqual(['disabled-decrement', 'disabled-increment'].map(id => enabled(disabled.getByTestId(id))), [false, false]);
  const atMinimum = await renderExample('NumberInput/NumberInput', 'StateAtMinimum');
  assert.deepEqual(['at-minimum-decrement', 'at-minimum-increment'].map(id => enabled(atMinimum.getByTestId(id))), [false, true]);
});

test('Guests: Up and Down step from the editor, Page keys by ten, Home and End go to the ends of the range', async () => {
  const screen = await renderExample('NumberInput/NumberInput', 'Guests');
  const field = () => screen.getByTestId('guests');
  const press = key => screen.key(field(), key);
  press('ArrowUp');
  assert.equal(value(screen, 'guests'), '3');
  press('ArrowDown');
  press('ArrowDown');
  press('ArrowDown');
  assert.equal(value(screen, 'guests'), '1', 'it stops at the minimum');
  press('PageUp');
  assert.equal(value(screen, 'guests'), '11');
  press('PageUp');
  assert.equal(value(screen, 'guests'), '12', 'and at the maximum');
  press('Home');
  assert.equal(value(screen, 'guests'), '1');
  press('End');
  assert.equal(value(screen, 'guests'), '12');
});

test('Weight: a spin button whose value is read with its unit; leaving the field settles it', async () => {
  const screen = await renderExample('NumberInput/NumberInput', 'Weight');
  const field = () => screen.getByTestId('weight');
  assert.equal(field().props.role, 'spinbutton');
  assert.deepEqual([field().props.ariaValueNow, field().props.ariaValueMin, field().props.ariaValueMax, field().props.ariaValueText], [71.5, 0, undefined, '71.5 kg']);
  assert.deepEqual(described(screen, field()), [], 'the unit is in the value, not read twice');
  screen.key(field(), 'ArrowUp');
  assert.equal(field().props.ariaValueText, '71.6 kg');
  screen.type(field(), '-4');
  assert.equal(value(screen, 'weight'), '-4', 'while typing the number is the person\'s');
  screen.blur(field());
  assert.equal(value(screen, 'weight'), '0', 'below the minimum it settles on the minimum');
  screen.type(field(), '');
  assert.deepEqual(described(screen, field()), ['kg'], 'empty, the unit is read as the description');
});

test('a step written in scientific notation moves by that step, not by a rounded whole', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { NumberInput } from '@liulidesign/core/NumberInput';
    export function render() {
      const n = useLocal<number | null>(0);
      return <page><NumberInput label="Gain" bind={n} step={1e-7} decrementLabel="Less" incrementLabel="More" data-testid="n" /><text data-testid="out">{JSON.stringify(n.value)}</text></page>;
    }
  `);
  screen.press(screen.getByTestId('n-increment'));
  screen.press(screen.getByTestId('n-increment'));
  assert.equal(textOf(screen.getByTestId('out')), '2e-7');
});

test('Budget: formatted while not edited and read so; plain while edited; checked on leaving, after settling', async () => {
  const screen = await renderExample('NumberInput/NumberInput', 'Budget');
  const field = () => screen.getByTestId('budget');
  assert.deepEqual([field().props.inputValue, field().props.ariaValueText], ['1,250.00', '$ 1,250.00']);
  screen.focus(field());
  assert.equal(field().props.inputValue, '1250');
  screen.type(field(), '2400.5');
  assert.equal(field().props.ariaInvalid, undefined, 'not checked while typing');
  screen.blur(field());
  assert.equal(field().props.inputValue, '2,400.50');
  assert.deepEqual(described(screen, field()).at(-1), 'More than last month\'s spending, $2,000.00.');
  // A value set after the field is left is rounded to its decimals: the number changes, the formatting stays.
  screen.type(field(), '2400.555');
  assert.equal(field().props.inputValue, '2,400.56');
});

test('Guests: a held stepper keeps stepping and stops at the end', async () => {
  const screen = await renderExample('NumberInput/NumberInput', 'Guests');
  const more = () => screen.getByTestId('guests-increment');
  screen.hold(more(), 450);
  assert.equal(value(screen, 'guests'), '7', 'a press, then one every 100 ms');
  screen.hold(more(), 2000);
  assert.equal(value(screen, 'guests'), '12', 'it stops where the stepper is disabled');
  screen.hold(screen.getByTestId('guests-decrement'), 250);
  assert.equal(value(screen, 'guests'), '9');
});

test('a typed number keeps its decimals, unless decimals rounds it as the field is left', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { NumberInput } from '@liulidesign/core/NumberInput';
    export function render() {
      const any = useLocal<number | null>(1), whole = useLocal<number | null>(1);
      return <page>
        <NumberInput label="Any" bind={any} decrementLabel="Less" incrementLabel="More" data-testid="any" />
        <NumberInput label="Whole" bind={whole} decimals={0} decrementLabel="Less" incrementLabel="More" data-testid="whole" />
      </page>;
    }`);
  for (const id of ['any', 'whole']) {
    screen.focus(screen.getByTestId(id));
    screen.type(screen.getByTestId(id), '2.6');
    screen.blur(screen.getByTestId(id));
  }
  assert.deepEqual([value(screen, 'any'), value(screen, 'whole')], ['2.6', '3']);
});

test('blur and autofill settle tiny decimals and clamp to the same range', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { NumberInput } from '@liulidesign/core/NumberInput';
    export function render() {
      const amount = useLocal<number | null>(1);
      return <page><NumberInput label="Amount" bind={amount} min={0} max={10} decimals={2} data-testid="amount" /></page>;
    }`);
  const field = () => screen.getByTestId('amount');
  screen.focus(field());
  screen.type(field(), '0.0000001');
  screen.blur(field());
  assert.equal(value(screen, 'amount'), '0');
  screen.type(field(), '99');
  assert.equal(value(screen, 'amount'), '10');
});
