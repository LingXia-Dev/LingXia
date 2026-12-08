import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample } from '../testing/harness.mjs';

const tokens = (screen, id) => screen.queryAll(node => node.testId?.startsWith(`${id}-token-`) && !node.testId.endsWith('-remove')).map(textOf);

test('Tags: a comma or Enter turns the text into a token; a pasted list splits; a repeat is not added', async () => {
  const screen = await renderExample('Tokenizer/Tokenizer', 'Tags');
  const editor = () => screen.getByTestId('tags');
  assert.deepEqual([screen.getByTestId('tags-box').props.role, editor().props.ariaLabel], ['group', 'Tags']);
  screen.type(editor(), 'harbour, isl');
  assert.deepEqual(tokens(screen, 'tags'), ['ferries', 'summer', 'harbour']);
  assert.equal(editor().props.inputValue, 'isl', 'the unfinished entry stays');
  screen.type(editor(), 'island');
  screen.key(editor(), 'Enter');
  assert.deepEqual(tokens(screen, 'tags'), ['ferries', 'summer', 'harbour', 'island']);
  assert.equal(editor().props.inputValue, '');
  screen.type(editor(), 'boats; summer\npier,');
  assert.deepEqual(tokens(screen, 'tags'), ['ferries', 'summer', 'harbour', 'island', 'boats', 'pier']);
  const remove = screen.getByTestId('tags-token-ferries-remove');
  assert.equal(remove.props.ariaLabel, 'Remove ferries');
  screen.press(remove);
  assert.equal(tokens(screen, 'tags')[0], 'summer');
});

test('Recipients: a refused entry stays in the editor with the reason as the field\'s error; leaving keeps a good one', async () => {
  const screen = await renderExample('Tokenizer/Tokenizer', 'Recipients');
  const editor = () => screen.getByTestId('invite');
  screen.type(editor(), 'sam@pier.co, ana');
  screen.key(editor(), 'Enter');
  assert.deepEqual(tokens(screen, 'invite'), ['mira@harbour.co', 'sam@pier.co']);
  assert.equal(editor().props.inputValue, 'ana');
  assert.ok(screen.getByText('"ana" is not an email address.'));
  screen.type(editor(), 'ana@lima.co');
  assert.equal(screen.queryAll(node => textOf(node) === '"ana" is not an email address.').length, 0, 'typing clears the reason');
  screen.blur(editor());
  assert.deepEqual(tokens(screen, 'invite'), ['mira@harbour.co', 'sam@pier.co', 'ana@lima.co']);
});

test('Topics: suggestions narrow as text is typed; arrows and Return take one, the typed text is offered as new', async () => {
  const screen = await renderExample('Tokenizer/Tokenizer', 'Topics');
  const editor = () => screen.getByTestId('topics');
  const offered = () => screen.queryAll(node => /^topics-(suggestion-.+|create)$/.test(node.testId ?? '')).map(textOf);
  assert.deepEqual(offered(), [], 'nothing offered before typing');
  screen.type(editor(), 'des');
  assert.deepEqual(offered(), ['design', 'design systems', 'Add “des”']);
  assert.equal(editor().props.role, 'combobox');
  screen.key(editor(), 'ArrowDown');
  screen.key(editor(), 'ArrowDown');
  assert.equal(editor().props.ariaActiveDescendant, screen.getByTestId('topics-suggestion-design systems').props.elementId);
  screen.key(editor(), 'Enter');
  assert.deepEqual(tokens(screen, 'topics'), ['research', 'design systems']);
  assert.equal(editor().props.inputValue, '');
  screen.type(editor(), 'res');
  assert.deepEqual(offered(), ['Add “res”'], 'an entry already there is not offered');
  screen.press(screen.getByTestId('topics-create'));
  assert.deepEqual(tokens(screen, 'topics'), ['research', 'design systems', 'res']);
});

test('Topics: a sixth entry is refused with the reason; Backspace takes the last back; clear removes them all', async () => {
  const screen = await renderExample('Tokenizer/Tokenizer', 'Topics');
  const editor = () => screen.getByTestId('topics');
  screen.type(editor(), 'a, b, c, d, e,');
  assert.deepEqual(tokens(screen, 'topics'), ['research', 'a', 'b', 'c', 'd']);
  assert.equal(editor().props.inputValue, 'e');
  assert.ok(screen.getByText('Up to 5 entries'));
  screen.type(editor(), '');
  screen.key(editor(), 'Backspace');
  assert.deepEqual(tokens(screen, 'topics'), ['research', 'a', 'b', 'c']);
  screen.press(screen.getByTestId('topics-clear'));
  assert.deepEqual(tokens(screen, 'topics'), []);
  assert.equal(screen.queryAll(node => node.testId === 'topics-clear').length, 0, 'nothing left to clear');
});
