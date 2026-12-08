import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample, renderPage } from '../testing/harness.mjs';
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
  assert.match(text(list.props.gridTemplateColumns), /fit-content\(40%\)/, 'one label column, as wide as the widest label up to 40%');
  assert.equal(due.props.display, 'contents', 'a pair is a list item with no box: its cells sit in the list\'s columns');
  assert.equal(textOf(value), '9 November 2026', 'a test reads the value itself');
  const [label] = due.children;
  assert.deepEqual([label.props.color, label.props.fontSize, label.props.flexBasis], ['text-muted', 13, undefined]);
  assert.deepEqual([value.props.color, value.props.minWidth], ['text', 0]);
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

test('Shortened: the first pairs and a "Show all"; a press shows the rest and reads as expanded', async () => {
  const screen = await renderExample('MetadataList/MetadataList', 'Shortened');
  const more = () => screen.getByTestId('photo-more');
  assert.equal(screen.getByTestId('photo').children.length, 4);
  assert.deepEqual([textOf(more()), more().props.ariaExpanded], ['Show all 7', 0]);
  screen.press(more());
  assert.equal(screen.getByTestId('photo').children.length, 7);
  assert.deepEqual([textOf(more()), more().props.ariaExpanded], ['Show fewer', 1]);
  screen.press(more());
  assert.equal(screen.getByTestId('photo').children.length, 4);
});

test('maxItems never hides a single pair: the button would take its line', async () => {
  const screen = await renderPage(`
    import { MetadataList } from '@liulidesign/core/MetadataList';
    const items = [0, 1, 2, 3, 4].map(at => ({ id: 'k' + at, label: 'L' + at, value: 'V' + at }));
    export function render() {
      return <page><MetadataList label="Details" maxItems={4} items={items} data-testid="d" /></page>;
    }
  `);
  assert.equal(screen.getByTestId('d').children.length, 5);
  assert.equal(screen.queryAll(node => node.testId === 'd-more').length, 0);
});
