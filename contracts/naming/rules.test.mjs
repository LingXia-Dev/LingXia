import assert from 'node:assert/strict';
import { test } from 'node:test';
import { britishIn, kebab, nameFindings, timeName } from './rules.mjs';

const rules = (name, options) => nameFindings(name, options).map(([rule]) => rule);

test('a public name: abbreviations, concepts, bounds, test id and acronym casing', () => {
  assert.deepEqual(rules('maxRows'), []);
  assert.deepEqual(rules('rowsMax'), ['bounds']);
  assert.deepEqual(rules('btnLabel'), ['abbreviation']);
  assert.deepEqual(rules('onChoose'), ['concept']);
  assert.deepEqual(rules('testId'), ['test-id']);
  assert.deepEqual(rules('imageURL'), ['id-casing']);
  assert.deepEqual(rules('userId'), []);
});

test('an event number naming a list place ends in Index; elsewhere from/to are offsets', () => {
  assert.deepEqual(rules('from', { number: true, owner: 'ReorderEvent' }), ['index-name']);
  assert.deepEqual(rules('fromIndex', { number: true, owner: 'ReorderEvent' }), []);
  assert.deepEqual(rules('from', { number: true, owner: 'JinshuTextOp' }), []);
  assert.deepEqual(rules('totalItems', { number: true }), ['count']);
});

test('spelling, values and time names', () => {
  assert.deepEqual(britishIn('the colour of a centred label, cancelled, 12 kilometres'), ['colour', 'centred', 'cancelled', 'kilometres']);
  assert.deepEqual(britishIn('the color of a centered label'), []);
  assert.ok(kebab.test('bottom-end') && kebab.test('E_ABORT') && !kebab.test('bottomEnd'));
  assert.ok(timeName.test('closeDelay') && timeName.test('duration') && !timeName.test('count'));
});
