import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { described, renderExample } from '../testing/harness.mjs';

test('Address: one column until the form is measured wide enough, then two, with a span taking the whole line', async () => {
  const screen = await renderExample('FormLayout/FormLayout', 'Address');
  const form = () => screen.getByTestId('address');
  const fields = () => form().children[0];
  const span = () => screen.getByTestId('street');
  const spanOf = node => (node.props.gridColumn !== undefined || node.props.gridColumnSpan !== undefined || !node.parent ? node : spanOf(node.parent));
  assert.equal(fields().props.gridTemplateColumns, undefined, 'a column on a phone, and before any measurement');
  screen.layout(form(), { width: 328, height: 600 });
  assert.equal(fields().props.gridTemplateColumns, undefined);
  screen.layout(form(), { width: 640, height: 400 });
  assert.ok(fields().props.gridTemplateColumns, 'two columns from 560 pt');
  assert.ok(JSON.stringify(spanOf(span()).props).includes('2'), 'the street takes both');
  assert.equal(fields().children.length, 7, 'the fields keep their written order');
});

test('Address: the actions follow the fields, at the end edge', async () => {
  const screen = await renderExample('FormLayout/FormLayout', 'Address');
  const actions = screen.getByTestId('address').children[1];
  assert.deepEqual([actions.props.flexDirection, actions.props.justify, actions.props.flexWrap], ['row', 'end', 'wrap']);
  assert.deepEqual(actions.children.map(textOf), ['Cancel', 'Save address']);
});

test('Address and Profile: a form marks one kind of field, never both', async () => {
  const marks = screen => ({ stars: screen.queryAll(node => node.tag === 'span' && textOf(node) === ' *').length, optional: screen.queryAll(node => node.tag === 'text' && node.text === 'optional').length });
  const address = await renderExample('FormLayout/FormLayout', 'Address');
  assert.deepEqual(marks(address), { stars: 0, optional: 1 }, 'marks="optional": six required fields, no asterisk; the notes say optional without being told');
  const notes = address.queryAll(node => node.tag === 'textarea')[0];
  assert.deepEqual(described(address, notes), ['optional'], 'and it is read with the field');
  assert.deepEqual(marks(await renderExample('FormLayout/FormLayout', 'Profile')), { stars: 1, optional: 0 });
});

test('Settings: labels go beside from 480 pt a field, with the help under the control; above on a phone and before measuring', async () => {
  const screen = await renderExample('FormLayout/FormLayout', 'Settings');
  const email = () => screen.getByTestId('settings-email');
  const columnOf = node => (node.parent.props.flexDirection === 'row' && node.parent.children.length === 2 && node.parent.children[0].props.flexBasis !== undefined ? node : columnOf(node.parent));
  const isBeside = () => screen.queryAll(node => node.tag === 'text' && textOf(node) === 'Email').some(label => label.parent?.parent?.props.flexDirection === 'row');
  assert.equal(isBeside(), false, 'before measuring');
  screen.layout(screen.getByTestId('settings'), { width: 400, height: 600 });
  assert.equal(isBeside(), false, 'on a phone');
  screen.layout(screen.getByTestId('settings'), { width: 640, height: 400 });
  assert.equal(isBeside(), true);
  const column = columnOf(email());
  assert.ok(column.children.some(node => textOf(node) === 'Where receipts and sign-in codes go.'), 'the help sits under the control, not under the label');
  assert.deepEqual([email().props.ariaLabel, described(screen, email())], ['Email', ['Where receipts and sign-in codes go.']], 'named and described as above');
});
