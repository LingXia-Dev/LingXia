// A few words of each history step, as every page gets them.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { createDocument, divider, image, list, listItem, paragraph, table } from '../schema/index.ts';
import { createJinshuSource, fakeChannel, serveOn } from '../testing/source.mjs';

const person = { kind: 'person', id: 'editor' };
let batches = 0;
/** What history says of `steps`, each a batch of ops from a page: typed where it is text. */
const wordsOf = (blocks, ...steps) => {
  const source = createJinshuSource({ key: 'w', defaultDoc: createDocument({ blocks }) });
  const page = fakeChannel();
  serveOn(source, { role: 'editor' }, page);
  for (const ops of steps) {
    page.emit({ t: 'ops', batch: { batchId: `b${++batches}`, origin: person, base: source.getState().revision, mode: 'direct', ops }, ...(ops.every(({ op }) => op === 'text') ? { goesOn: source.getState().history.at(-1)?.batchId } : {}) });
    assert.ok(page.sent.some(({ t, batchId }) => t === 'ack' && batchId === `b${batches}`));
  }
  return source.getState().history.at(-1).words;
};
const text = (from, to, insert, blockId = 'p', field) => ({ op: 'text', target: { blockId, ...(field ? { field } : {}) }, from, to, insert: insert ? [{ text: insert }] : [] });
const typed = (at, words) => [...words].map((c, i) => [text(at + i, at + i, c)]);

test('typing is told by all the words typed in one go, not by the last key', () => {
  assert.deepEqual(wordsOf([paragraph('Buy ', { id: 'p' })], ...typed(4, 'oat milk')), { kind: 'wrote', text: 'oat milk' });
  // Typed, taken back and typed again.
  assert.deepEqual(wordsOf([paragraph('Buy ', { id: 'p' })], ...typed(4, 'soy'), [text(4, 7, '')], ...typed(4, 'oat')), { kind: 'wrote', text: 'oat' });
  // Before what was typed first, and after it.
  assert.deepEqual(wordsOf([paragraph('a  z', { id: 'p' })], [text(2, 2, 'mm')], [text(2, 2, 'l')], [text(5, 5, 'n')]), { kind: 'wrote', text: 'lmmn' });
});

test('a change inside a word gives the word, and words taken out are told as they were', () => {
  const blocks = [paragraph('Buy some mil today', { id: 'p' })];
  assert.deepEqual(wordsOf(blocks, [text(12, 12, 'k')]), { kind: 'wrote', text: 'milk' });
  assert.deepEqual(wordsOf(blocks, [text(3, 8, '')]), { kind: 'removed', text: 'some' });
  assert.deepEqual(wordsOf(blocks, [text(11, 12, '')]), { kind: 'wrote', text: 'mi' });
  assert.deepEqual(wordsOf([paragraph('今天去买牛奶', { id: 'p' })], [text(4, 4, '燕麦')]), { kind: 'wrote', text: '燕麦' }, 'Chinese has no spaces to stop at');
});

test('a block added, deleted, moved, replaced or formatted is told by its own words', () => {
  const blocks = [paragraph('First one', { id: 'p' }), paragraph('Second one', { id: 'q' }), divider({ id: 'd' })];
  assert.deepEqual(wordsOf(blocks, [{ op: 'insert', at: { end: 'doc' }, blocks: [paragraph('New here')] }]), { kind: 'wrote', text: 'New here' });
  assert.deepEqual(wordsOf(blocks, [{ op: 'delete', id: 'q' }]), { kind: 'removed', text: 'Second one' });
  assert.deepEqual(wordsOf(blocks, [{ op: 'move', id: 'q', to: { before: 'p' } }]), { kind: 'about', text: 'Second one' });
  assert.deepEqual(wordsOf(blocks, [{ op: 'replace', id: 'q', blocks: [paragraph('Second two')] }]), { kind: 'wrote', text: 'two' });
  assert.deepEqual(wordsOf(blocks, [{ op: 'mark', target: { blockId: 'p' }, from: 0, to: 5, add: { bold: true } }]), { kind: 'formatted', text: 'First' });
  assert.deepEqual(wordsOf(blocks, [{ op: 'edit', id: 'p', find: 'First', replace: 'Best' }]), { kind: 'wrote', text: 'Best' });
  assert.deepEqual(wordsOf(blocks, [{ op: 'set-meta', title: 'Shopping' }]), { kind: 'wrote', text: 'Shopping' });
  assert.equal(wordsOf(blocks, [{ op: 'delete', id: 'd' }]), undefined, 'a line has no words');
  assert.deepEqual(wordsOf([image('lx://a.png', { alt: 'A chart', id: 'i' }), paragraph('x')], [{ op: 'delete', id: 'i' }]), { kind: 'removed', text: 'A chart' });
});

test('an item, a cell and a row are told by their words', () => {
  const items = [list('bullet', [listItem('one', { id: 'i1' }), listItem('two', { id: 'i2' })], { id: 'l' }), table(['A', 'B'], [['x', 'y']], { id: 't' })];
  assert.deepEqual(wordsOf(items, [text(3, 3, ' more', 'i2')]), { kind: 'wrote', text: 'more' });
  assert.deepEqual(wordsOf(items, [{ op: 'delete', id: 'i2' }]), { kind: 'removed', text: 'two' });
  assert.deepEqual(wordsOf(items, [text(0, 1, '12', 't', { cell: [items[1].rows[1].id, 0] })]), { kind: 'wrote', text: '12' });
  assert.deepEqual(wordsOf(items, [{ op: 'table-row', id: 't', action: 'delete', rowId: items[1].rows[1].id }]), { kind: 'removed', text: 'x y' });
});

test('the words are few, on one line, and end on a whole character', () => {
  const { text: cut } = wordsOf([paragraph('', { id: 'p' })], [{ op: 'insert', at: { end: 'doc' }, blocks: [paragraph(`${'x'.repeat(59)}${'😀'.repeat(10)}`)] }]);
  assert.ok(cut.length <= 61, `${cut.length}`);
  assert.ok(cut.isWellFormed());
  assert.equal(wordsOf([paragraph('', { id: 'p' })], [{ ...text(0, 0, ''), insert: [{ text: 'one' }, { break: true }, { text: '  two' }] }]).text, 'one two');
});

test('no words where a step has a note, has no ops, or writes the whole document anew', async () => {
  const blocks = [paragraph('First one', { id: 'p' })];
  const noted = createJinshuSource({ key: 'w', defaultDoc: createDocument({ blocks }) });
  noted.apply([{ op: 'edit', id: 'p', find: 'First', replace: 'Best' }], { note: 'Tighten' });
  const [{ note, words }] = noted.getState().history;
  assert.deepEqual([note, words], ['Tighten', undefined]);
  assert.equal(wordsOf(blocks, [{ op: 'rewrite', markup: '<p>All new</p>' }]), undefined);
  // An op on a block the same batch brought.
  assert.deepEqual(wordsOf(blocks, [{ op: 'insert', at: { end: 'doc' }, blocks: [{ id: 'n', type: 'paragraph', runs: [] }] }, text(0, 0, 'Hello', 'n')]), { kind: 'wrote', text: 'Hello' });
});
