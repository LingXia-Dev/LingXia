import { test } from 'node:test';
import assert from 'node:assert/strict';
import { described, renderExample, renderPage } from '../testing/harness.mjs';
// Wire props arrive decoded, built in the page's realm; this copies them into the test's.
const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));

test('Country: named by its label, described by its help text, and the choice reaches the bound cell', async () => {
  const screen = await renderExample('Select/Select', 'Country');
  const select = screen.getByTestId('country');
  assert.equal(select.tag, 'select');
  assert.equal(select.props.ariaLabel, 'Country');
  assert.deepEqual(described(screen, select), ['Sets the currency and the tax on your invoices.']);
  const lane = select.parent.children.find(node => node !== select);
  assert.deepEqual([lane.props.ariaHidden, lane.props.pointerEvents, lane.children[0].tag, lane.children[0].props.color], [1, 'none', 'vector', 'text-muted'], 'one muted chevron, laid over the end padding, that takes no press');
  screen.select(select, 'fr');
  assert.equal(screen.getByTestId('country').props.inputValue, 'fr');
});

test('Required: invalid with the error as its description until a role is chosen; the owner option is disabled', async () => {
  const screen = await renderExample('Select/Select', 'Required');
  const select = screen.getByTestId('role');
  assert.equal(select.props.ariaInvalid, 1);
  assert.deepEqual(described(screen, select), ['Only an owner can add another owner.', 'Choose a role for the invite.']);
  assert.equal(wire(select.props.selectOptions).find(option => option.value === 'owner').disabled, true);
  screen.select(select, 'editor');
  assert.equal(screen.getByTestId('role').props.ariaInvalid, undefined);
});

test('hasClear: shows a clear button when a value is chosen, keeps room for it before the chevron, and clears to empty', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { Select } from '@liulidesign/core/Select';
    export function render() {
      const value = useLocal<string | null>('us');
      const log = useLocal('');
      const changed = next => log.set(log.value + String(next) + '/' + String(value.value) + ';');
      return <page>
        <text data-testid="log">{log.value}</text>
        <Select label="Country" bind={value} onChange={changed} hasClear data-testid="c" items={[{ value: 'us', label: 'United States' }, { value: 'fr', label: 'France' }]} />
      </page>;
    }
  `);
  assert.equal(screen.getByTestId('c').props.paddingInlineEnd, 76);
  const clear = screen.getByTestId('c-clear');
  screen.press(clear);
  assert.equal(screen.getByTestId('c').props.inputValue, '');
  assert.equal(screen.getByTestId('c').props.paddingInlineEnd, 40);
  assert.deepEqual(screen.queryAll(node => node.testId === 'c-clear'), []);
  screen.select(screen.getByTestId('c'), 'fr');
  assert.equal(screen.getByTestId('log').text, 'null/null;fr/fr;');
});

test('Grouped: each option carries its group, in runs the list draws under headings', async () => {
  const screen = await renderExample('Select/Select', 'Grouped');
  const options = wire(screen.getByTestId('zone').props.selectOptions);
  assert.deepEqual(options.map(option => option.group ?? null),
    [null, 'Europe', 'Europe', 'Europe', 'Asia', 'Asia', 'Americas']);
  assert.equal(screen.getByTestId('zone').text, 'Berlin');
});

test('onFocus and onBlur run as the select takes and loses focus', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { Select } from '@liulidesign/core/Select';
    export function render() {
      const said = useLocal('');
      return <page>
        <Select label="Plan" value={null} onChange={() => {}} items={[{ value: 'm', label: 'Monthly' }]}
          onFocus={() => said.set(said.value + '+')} onBlur={() => said.set(said.value + '-')} data-testid="plan" />
        <text data-testid="said">{said.value}</text>
      </page>;
    }
  `);
  screen.focus(screen.getByTestId('plan'), { visible: true });
  screen.blur(screen.getByTestId('plan'), { visible: true });
  assert.equal(screen.getByTestId('said').text, '+-');
});
