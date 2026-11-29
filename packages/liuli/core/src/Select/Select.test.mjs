import { test } from 'node:test';
import assert from 'node:assert/strict';
import { described, renderExample } from '../testing/harness.mjs';
// Wire props arrive decoded since ABI 2, built in the page's realm; this copies them into the test's.
const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));

test('Country: named by its label, described by its help text, and the choice reaches the bound cell', async () => {
  const screen = await renderExample('Select/Select', 'Country');
  const select = screen.getByTestId('country');
  assert.equal(select.tag, 'select');
  assert.equal(select.props.accessibilityLabel, 'Country');
  assert.deepEqual(described(screen, select), ['Sets the currency and the tax on your invoices.']);
  screen.select(select, 'fr');
  assert.equal(screen.getByTestId('country').props.inputValue, 'fr');
});

test('Required: invalid with the error as its description until a role is chosen; the owner option is disabled', async () => {
  const screen = await renderExample('Select/Select', 'Required');
  const select = screen.getByTestId('role');
  assert.equal(select.props.stateInvalid, 1);
  assert.deepEqual(described(screen, select), ['Only an owner can add another owner.', 'Choose a role for the invite.']);
  assert.equal(wire(select.props.selectOptions).find(option => option.value === 'owner').disabled, true);
  screen.select(select, 'editor');
  assert.equal(screen.getByTestId('role').props.stateInvalid, undefined);
});

test('hasClear: shows a clear button when a value is chosen, reserves endInset, and clears to empty', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { Select } from '@liulidesign/core/Select';
    export function render() {
      const value = useLocal('v', 'us');
      return <page>
        <Select label="Country" bind={value} hasClear data-testid="c" items={[{ value: 'us', label: 'United States' }, { value: 'fr', label: 'France' }]} />
      </page>;
    }
  `);
  assert.equal(screen.getByTestId('c').props.endInset, 36);
  const clear = screen.getByTestId('c-clear');
  screen.press(clear);
  assert.equal(screen.getByTestId('c').props.inputValue, '');
  assert.equal(screen.getByTestId('c').props.endInset, undefined);
  assert.deepEqual(screen.queryAll(node => node.testId === 'c-clear'), []);
});
