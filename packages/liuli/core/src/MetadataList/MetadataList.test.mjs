import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing';
import { renderExample } from '../testing/harness.mjs';
// A wire prop as text, to match against: a structured one is its JSON.
const text = value => typeof value === 'string' ? value : JSON.stringify(value);

test('Invoice: a named list; each text pair is read as one phrase, and the value carries the test id', async () => {
  const screen = await renderExample('MetadataList/MetadataList', 'Invoice');
  const list = screen.getByTestId('invoice');
  assert.deepEqual([list.props.role, list.props.ariaLabel, list.children.length], ['list', 'Invoice details', 5]);
  const value = screen.getByTestId('invoice-due');
  const due = value.parent;
  assert.deepEqual([due.props.role, due.props.ariaLabel], ['listitem', 'Due: 9 November 2026']);
  assert.ok(due.children.every(node => node.props.ariaHidden === 1));
  assert.equal(textOf(value), '9 November 2026', 'a test reads the value itself');
  const [label] = due.children;
  assert.deepEqual([label.props.color, label.props.fontSize, label.props.flexBasis, label.props.shrink], ['text-muted', 13, '33.333333%', 0], 'the labels share a third of the row');
  assert.equal(label.props.widthPercent, undefined, 'a basis, not a width: at large text a word wider than a third widens the label instead of running into the value');
  assert.deepEqual([value.props.color, value.props.grow], ['text', 1]);
});

test('Invoice: a value drawn as a badge is read as itself after its label', async () => {
  const screen = await renderExample('MetadataList/MetadataList', 'Invoice');
  const value = screen.getByTestId('invoice-status');
  const status = value.parent;
  assert.equal(status.props.ariaLabel, undefined, 'no phrase stands in for what is drawn');
  assert.ok(status.children.every(node => node.props.ariaHidden !== 1), 'the label and the badge are both read');
  assert.equal(textOf(value), 'Overdue');
});

test('Stacked: each label over its value, two to a line', async () => {
  const screen = await renderExample('MetadataList/MetadataList', 'Stacked');
  const list = screen.getByTestId('file');
  assert.match(text(String(list.props.gridTemplateColumns)), /repeat\(2|1fr 1fr|^2$/);
  assert.deepEqual(screen.getByTestId('file-kind').parent.children.map(node => node.text), ['Kind', 'PDF document']);
});
