// Undo and redo among several authors: what each step wrote comes and goes with it, and nobody else's does.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { isDeepStrictEqual } from 'node:util';

import { registry, oldBadge, tasks, moveTasks, keepsTicks } from '../testing/tasks.mjs';
import { upgradeDocument, audio, callout, checkDocument, codeBlock, columns, createDocument, details, heading, image, inlineMath, list, listItem, mathBlock, paragraph, plainText, quote, splitInlinesAt, table, tableRow, documentToMarkup } from '../schema/internal.ts';
import { createJinshuSources } from './index.ts';
import { agentAs, applyBatch, createJinshuSource, fakeChannel, serveOn, settleConflict, suggestionsOf } from '../testing/source.mjs';

const ANN = { kind: 'person', id: 'ann' };
const BEN = { kind: 'person', id: 'ben' };
const AGENT = { kind: 'agent', id: 'helper' };
const FORMATS = ['json', 'markdown'];
const idle = () => new Promise(resolve => setImmediate(resolve));

const errorsIn = problems => problems.filter(p => p.severity === 'error');
const edit = (id, find, replace) => ({ op: 'edit', id, find, replace });
const text = (blockId, from, to, insert, field) => ({ op: 'text', target: { blockId, ...(field ? { field } : {}) }, from, to, insert: insert ? [{ text: insert }] : [] });
const line = (content, id) => paragraph(content, { id });

/** A source, and `go`, which applies a step as `origin` and gives its id. */
function opened(blocks, format = 'json', options = {}) {
  const source = createJinshuSource({ key: 'note', format, ...options, largeAgentEdits: 'direct', defaultDoc: createDocument({ blocks }) });
  let count = 0;
  const go = (origin, ...ops) => {
    const batchId = `b${++count}`;
    const res = applyBatch(source, { batchId, origin, base: source.getState().revision, ops });
    assert.deepEqual(errorsIn(res.problems), [], JSON.stringify(ops));
    return batchId;
  };
  return { source, go, doc: () => source.getState().doc };
}

/** The words of a document, block by block; a list or table as its own. */
const read = block =>
  block.items ? block.items.map(item => (item.blocks ? [plainText(item.runs), ...item.blocks.map(read)] : plainText(item.runs)))
    : block.rows ? block.rows.map(row => row.cells.map(cell => plainText(cell.runs)))
      : block.blocks ? block.blocks.map(read) : block.code ?? plainText(block.runs);

/** A table with the same value under both `heads`. */
const alike = (...heads) => [table(tableRow(heads, { id: 'head' }), [tableRow(['10', '10'], { id: 'r1' })], { id: 't' })];
const prices = () => [table(tableRow(['Cost', 'Paid'], { id: 'head' }), [tableRow(['10', '11'], { id: 'r1' }), tableRow(['30', '31'], { id: 'r2' })], { id: 't' })];
const cell = (row, column) => ({ cell: [row, column] });
const abc = () => [list('bullet', ['ant', 'bee', 'cat'].map(word => listItem(word, { id: word })), { id: 'l' })];
const items = (...ids) => ({ op: 'replace', id: 'l', blocks: [list('bullet', ids.map(id => listItem(id, { id })), { id: 'l' })] });

const parts = () => [heading(2, 'Public', { id: 'h1' }), line('plan', 'p'), heading(2, 'Private', { id: 'h2' }), line('notes', 'q')];

/** The person's step, someone's after it, and what is read once the first is undone. */
const KEPT = {
  'the word between two that changed': [[line('red green blue', 'p')], [edit('p', 'red', 'pink'), edit('p', 'blue', 'teal')], [edit('p', 'green', 'lime')], ['red lime blue']],
  'the word between two that changed, written as one field': [[line('red green blue', 'p')], [text('p', 0, 14, 'pink green teal')], [edit('p', 'green', 'lime')], ['red lime blue']],
  'a word put inside those the person typed': [[line('fox', 'p')], [text('p', 0, 0, 'red quick ')], [text('p', 4, 4, 'very ')], ['very fox']],
  'both paragraphs of a paste': [[line('old', 'p'), line('second', 'q')], [edit('p', 'old', 'new')], [{ op: 'replace', id: 'q', blocks: [line('first', 'q'), line('second', 'q2')] }], ['old', 'first', 'second']],
  'words in the second half of a split': [[line('one two three', 'p')], [{ op: 'split', id: 'p', at: 4, newId: 'q' }], [edit('q', 'three', 'ten')], ['one two ten']],
  'words on both sides of a merge': [[line('one', 'p'), line('two', 'q')], [{ op: 'merge', id: 'q' }], [text('p', 0, 0, 'my '), text('p', 9, 9, ' too')], ['my one', 'two too']],
  'words in a line that became a quote': [[line('one two', 'p')], [{ op: 'set-type', id: 'p', type: 'quote', childId: 'c' }], [edit('c', 'two', 'ten')], ['one ten']],
  'a block that was moved, and words in it': [[line('one', 'p'), line('two', 'q')], [edit('q', 'two', 'ten')], [{ op: 'move', id: 'q', to: { before: 'p' } }, edit('p', 'one', 'six')], ['two', 'six']],
  'a paragraph put behind one that was moved into its part': [parts(), [{ op: 'move', id: 'p', to: { after: 'q' } }], [{ op: 'insert', at: { after: 'p' }, blocks: [line('salary', 'n')] }], ['Public', 'plan', 'Private', 'notes', 'salary']],
  'a new line typed at the end of one that was moved': [parts(), [{ op: 'move', id: 'p', to: { after: 'h2' } }], [{ op: 'split', id: 'p', at: 4, newId: 'n' }, text('n', 0, 0, 'salary')], ['Public', 'plan', 'Private', 'salary', 'notes']],
  'both halves of a paragraph that was moved': [parts(), [{ op: 'move', id: 'p', to: { after: 'q' } }], [{ op: 'split', id: 'p', at: 2, newId: 'n' }], ['Public', 'pl', 'an', 'Private', 'notes']],
  'a paragraph under a heading that was renamed': [parts(), [edit('h2', 'Private', 'Secret')], [{ op: 'insert', at: { after: 'h2' }, blocks: [line('salary', 'n')] }], ['Public', 'plan', 'Private', 'salary', 'notes']],
  'a value under a column that moved': [prices(), [{ op: 'table-column', id: 't', action: 'move', index: 0, toIndex: 1 }], [text('t', 0, 2, '20', cell('r1', 0))], [[['Cost', 'Paid'], ['10', '20'], ['30', '31']]]],
  'a value beside a column that came': [prices(), [{ op: 'table-column', id: 't', action: 'insert', index: 0 }], [text('t', 0, 2, '20', cell('r1', 2))], [[['Cost', 'Paid'], ['10', '20'], ['30', '31']]]],
  'a value beside a column that went': [prices(), [{ op: 'table-column', id: 't', action: 'delete', index: 0 }], [text('t', 0, 2, '20', cell('r1', 0))], [[['Cost', 'Paid'], ['10', '20'], ['30', '31']]]],
  'a value in a row beside one that went': [prices(), [{ op: 'table-row', id: 't', action: 'delete', rowId: 'r1' }], [text('t', 0, 2, '40', cell('r2', 1)), { op: 'table-column', id: 't', action: 'insert', index: 1 }], [[['Cost', '', 'Paid'], ['10', '', '11'], ['30', '', '40']]]],
  'a value in a row that moved': [prices(), [{ op: 'table-row', id: 't', action: 'move', rowId: 'r2', before: 'r1' }], [text('t', 0, 2, '40', cell('r2', 1))], [[['Cost', 'Paid'], ['10', '11'], ['30', '40']]]],
  'a value under its heading in a table replaced by one with the columns swapped': [alike('Cost', 'Paid'), [{ op: 'replace', id: 't', blocks: alike('Paid', 'Cost') }], [text('t', 0, 2, '20', cell('r1', 0))], [[['Cost', 'Paid'], ['10', '20']]]],
  'and in a whole document written anew': [alike('Cost', 'Paid'), [{ op: 'rewrite', markup: documentToMarkup(createDocument({ blocks: alike('Paid', 'Cost') })) }], [text('t', 0, 2, '20', cell('r1', 0))], [[['Cost', 'Paid'], ['10', '20']]]],
  'two lines that were joined before they became a quote': [[line('one ', 'p'), line('two', 'q')], [{ op: 'merge', id: 'q' }], [{ op: 'set-type', id: 'p', type: 'quote', childId: 'c' }], [['one '], 'two']],
  'an item of a list whose others moved': [abc(), [items('cat', 'ant', 'bee')], [edit('bee', 'bee', 'bear')], [['ant', 'bear', 'cat']]],
  'an item beside one that came, and one that went': [abc(), [{ op: 'replace', id: 'l', blocks: [list('bullet', [listItem('new', { id: 'n' }), listItem('bee', { id: 'bee' }), listItem('cat', { id: 'cat' })], { id: 'l' })] }], [edit('cat', 'cat', 'cow')], [['ant', 'bee', 'cow']]],
};

for (const format of FORMATS) {
  test(`undo of an earlier step keeps what others wrote, where they wrote it (${format})`, () => {
    for (const [name, [blocks, first, second, expected]] of Object.entries(KEPT)) {
      for (const other of [BEN, AGENT]) {
        const { source, go, doc } = opened(blocks, format);
        const start = doc();
        const step = go(ANN, ...first);
        const later = go(other, ...second);
        const both = doc();
        assert.deepEqual(errorsIn(source.undo(step).problems), [], name);
        assert.deepEqual(doc().blocks.map(read), expected, name);
        assert.deepEqual(errorsIn(source.redo().problems), [], name);
        assert.deepEqual(doc(), both, `${name}: redo`);
        for (const batch of [step, later]) assert.deepEqual(errorsIn(source.undo(batch).problems), [], `${name}: both, the first one first`);
        assert.deepEqual(doc(), start, `${name}: both undone`);
      }
    }
  });
}

/** What someone did to the very words or block of the step before, so its undo asks; and what is read once it is forced. */
const ASKED = {
  'the word typed was replaced': [[line('fox', 'p')], [text('p', 0, 0, 'red ')], [text('p', 0, 3, 'big')], ['fox']],
  'the same word stands beside the one replaced': [[line('red fox', 'p')], [text('p', 0, 0, 'red ')], [text('p', 0, 3, 'big')], ['red fox']],
  'the word typed got an ending': [[line('the', 'p')], [text('p', 3, 3, ' cat')], [text('p', 7, 7, 's')], ['the']],
  'a word stands where one was taken out': [[line('a very good day', 'p')], [text('p', 2, 7, '')], [text('p', 0, 6, 'Monday')], ['a very good day']],
  'words are in the block that came': [[line('fox', 'p')], [{ op: 'insert', at: { after: 'p' }, blocks: [line('red', 'q')] }], [text('q', 3, 3, ' hen')], ['fox']],
  'the word typed was made a link': [[line('see ', 'p')], [text('p', 4, 4, 'here')], [{ op: 'mark', target: { blockId: 'p' }, from: 4, to: 8, add: { link: 'https://example.org' } }], ['see ']],
  'a formula came into what had been code': [[codeBlock('area ', { id: 'p' })], [{ op: 'set-type', id: 'p', type: 'paragraph' }], [{ ...text('p', 5, 5), insert: [inlineMath('r^2')] }], ['area r^2']],
  'a value stands under a heading that nothing before it answers to': [alike('Cost', 'Paid'), [{ op: 'replace', id: 't', blocks: alike('Left', 'Right') }], [text('t', 0, 2, '20', cell('r1', 0))], [[['Cost', 'Paid'], ['10', '10']]]],
  'a value was written under the new name of its column': [prices(), [text('t', 0, 4, 'Left', cell('head', 0))], [text('t', 0, 2, '20', cell('r1', 0))], [[['Cost', 'Paid'], ['20', '11'], ['30', '31']]]],
  'a word of what had been code was struck out': [[codeBlock('old word', { id: 'p' })], [{ op: 'set-type', id: 'p', type: 'paragraph' }], [{ op: 'mark', target: { blockId: 'p' }, from: 0, to: 3, add: { strike: true } }], ['old word']],
  'a paragraph is under the heading that came': [[line('plan', 'p')], [{ op: 'insert', at: { end: 'doc' }, blocks: [heading(2, 'Private', { id: 'h' })] }], [{ op: 'insert', at: { after: 'h' }, blocks: [line('salary', 'n')] }], ['plan', 'salary']],
  'a paragraph was moved under what became a heading': [[line('Private', 'h'), line('plan', 'p')], [{ op: 'set-type', id: 'h', type: 'heading', level: 2 }], [{ op: 'move', id: 'h', to: { after: 'p' } }, { op: 'insert', at: { after: 'h' }, blocks: [line('salary', 'n')] }], ['plan', 'Private', 'salary']],
  'a paragraph is in a quote under the heading that moved': [[heading(2, 'Private', { id: 'h' }), heading(2, 'Public', { id: 'h2' }), quote([line('notes', 'c')], { id: 'q' })], [{ op: 'move', id: 'h', to: { after: 'h2' } }], [{ op: 'insert', at: { after: 'c' }, blocks: [line('salary', 'n')] }], ['Private', 'Public', ['notes', 'salary']]],
  'the block was taken out': [[line('fox', 'p'), line('hen', 'q')], [edit('p', 'fox', 'cat')], [{ op: 'delete', id: 'p' }], ['fox', 'hen']],
};

test('undo asks where a later step wrote over the same words; forced, it gives those up, and redo brings them back', () => {
  for (const [name, [blocks, first, second, forced]] of Object.entries(ASKED)) {
    const { source, go, doc } = opened(blocks);
    const step = go(ANN, ...first);
    go(AGENT, ...second);
    const both = doc();
    assert.deepEqual(source.undo(step).changedBy, [AGENT], name);
    assert.equal(doc(), both, name);
    assert.deepEqual(errorsIn(source.undo(step, { includeLaterEdits: true }).problems), [], name);
    assert.deepEqual(doc().blocks.map(read), forced, name);
    assert.deepEqual(errorsIn(source.redo().problems), [], name);
    assert.deepEqual(doc(), both, name);
  }
});

test('everyone whose work would go with an undo is named, and forced, only theirs goes', () => {
  const { source, go, doc } = opened([line('red green blue', 'p')]);
  const step = go(ANN, edit('p', 'red', 'pink'), edit('p', 'blue', 'teal'));
  go(AGENT, edit('p', 'pink', 'plum'));
  go(BEN, edit('p', 'teal', 'gold'));
  go(BEN, edit('p', 'green', 'lime'));
  const all = doc();
  assert.deepEqual(source.undo(step).changedBy, [AGENT, BEN]);
  source.undo(step, { includeLaterEdits: true });
  assert.equal(read(doc().blocks[0]), 'red lime blue');
  source.redo();
  assert.deepEqual(doc(), all);
});

test('redo brings back all of a step, or waits until it can', () => {
  const { source, go, doc } = opened([line('old', 'p')]);
  const added = go(AGENT, { op: 'insert', at: { after: 'p' }, blocks: [line('new', 'q')] });
  go(ANN, text('p', 0, 0, 'my '), text('q', 0, 0, 'my '));
  const all = doc();
  source.undo();
  agentAs(source, AGENT).undo(added);
  assert.deepEqual([source.redo().changedBy, doc().blocks.map(read), source.getState().canRedo], [[AGENT], ['old'], true]);
  source.redo({ includeLaterEdits: true });
  assert.deepEqual(doc().blocks.map(read), ['my old']);
});

test('a redo that would bring nothing back, or not where it was, waits until it can', () => {
  for (const op of [{ op: 'mark', target: { blockId: 'q' }, from: 0, to: 3, add: { bold: true } }, { op: 'move', id: 'p', to: { after: 'q' } }]) {
    const { source, go, doc } = opened([line('one', 'p'), line('two', 'q'), line('six', 'r')]);
    go(ANN, op);
    const all = doc();
    source.undo();
    const gone = go(AGENT, { op: 'delete', id: 'q' });
    const left = doc();
    assert.deepEqual([source.redo().changedBy, doc(), source.getState().canRedo], [[AGENT], left, true], op.op);
    agentAs(source, AGENT).undo(gone);
    assert.deepEqual([errorsIn(source.redo().problems), doc()], [[], all], op.op);
  }
});

/** A step, and one after it that changes nothing. */
const TWICE = {
  bold: Array(2).fill({ op: 'mark', target: { blockId: 'p' }, from: 0, to: 3, add: { bold: true } }),
  'the same link': Array(2).fill({ op: 'mark', target: { blockId: 'p' }, from: 0, to: 3, add: { link: 'https://example.org' } }),
  'a column to where it is': [[0, 1], [1, 1]].map(([index, toIndex]) => ({ op: 'table-column', id: 't', action: 'move', index, toIndex })),
};

test('what changes nothing is no step: Undo takes back the one before it, and what was undone can still come back', () => {
  for (const [name, [op, again]] of Object.entries(TWICE)) {
    const { source, go, doc } = opened([line('one', 'p'), ...prices()]);
    go(ANN, text('p', 3, 3, ' two'));
    const typed = doc();
    const step = go(ANN, op);
    const done = doc();
    go(ANN, again);
    assert.deepEqual([source.undo().batchId, doc()], [step, typed], name);
    go(ANN, { op: 'move', id: 't', to: { after: 'p' } });
    source.redo();
    assert.deepEqual(doc(), done, name);
  }
});

test('what is bold already is not made so by a longer stretch around it, and stays when that is undone', () => {
  const { source, go, doc } = opened([line('one two', 'p')]);
  const bold = to => ({ op: 'mark', target: { blockId: 'p' }, from: 0, to, add: { bold: true } });
  const first = go(AGENT, bold(3));
  const then = go(ANN, bold(7));
  source.undo(then);
  assert.deepEqual(doc().blocks[0].runs, [{ text: 'one', bold: true }, { text: ' two' }]);
  source.redo();
  source.undo(first);
  assert.deepEqual(doc().blocks[0].runs, [{ text: 'one' }, { text: ' two', bold: true }]);
});

test('a sound with a title and what is said in it comes back with redo', () => {
  const { source, go, doc } = opened([line('one', 'p')]);
  go(ANN, { op: 'insert', at: { after: 'p' }, blocks: [audio('talk.mp3', { id: 'u', title: 'Talk', transcript: [line('Hello', 'u1')] })] });
  const added = doc();
  source.undo();
  assert.deepEqual(errorsIn(source.redo().problems), []);
  assert.deepEqual(doc(), added);
});

/** Sent from a page that had not seen the step before: it says so where it would act on what that step did. */
test('an edit made before someone changed what stands around or in its block is not applied', () => {
  const stale = (origin, options, first, second) => {
    const { source, go, doc } = opened([line('one', 'p'), line('two', 'q')], 'json', options);
    const { revision: base } = source.getState();
    go(ANN, first);
    const before = doc();
    const { problems } = applyBatch(source, { batchId: 'late', origin, base, ops: [second] });
    assert.deepEqual([problems.map(p => p.code), doc()], [['CHANGED_SINCE'], before]);
  };
  const merge = { op: 'merge', id: 'q' };
  for (const origin of [BEN, AGENT]) stale(origin, {}, { op: 'insert', at: { after: 'p' }, blocks: [heading(2, 'New part', { id: 'h' })] }, merge);
  stale(AGENT, {}, edit('p', 'one', 'six'), merge);
  const alsoLast = op => ({ accept: true, ops: op.id === 'p' ? [op, edit('q', 'two', 'ten')] : [op] });
  stale(AGENT, { beforeApply: alsoLast }, edit('p', 'one', 'six'), { op: 'replace', id: 'q', blocks: [line('mine', 'q')] });
});

/** What holds others, and what someone puts into it or takes out. */
const HELD = {
  'an item beside another': [abc(), 'l', { op: 'insert', at: { after: 'ant' }, blocks: [list('bullet', [listItem('new', { id: 'n' })], { id: 'x' })] }],
  'an item gone': [abc(), 'l', { op: 'delete', id: 'bee' }],
  'a list moved into it': [[...abc(), line('one', 'p'), list('bullet', [listItem('new', { id: 'n' })], { id: 'x' })], 'l', { op: 'move', id: 'x', to: { after: 'cat' } }],
  'a paragraph in an item': [abc(), 'l', { op: 'insert', at: { end: 'bee' }, blocks: [line('new', 'n')] }],
  'a paragraph moved into a quote': [[quote([line('one', 'c')], { id: 'q' }), line('new', 'n')], 'q', { op: 'move', id: 'n', to: { end: 'q' } }],
  'a paragraph moved out of a callout': [[callout('tip', [line('one', 'c'), line('new', 'n')], { id: 'q' })], 'q', { op: 'move', id: 'n', to: { after: 'q' } }],
  'a paragraph in details': [[details('More', [line('one', 'c')], { id: 'q' })], 'q', { op: 'insert', at: { start: 'q' }, blocks: [line('new', 'n')] }],
  'a paragraph in a column': [[columns([{ id: 'k1', blocks: [line('one', 'c')] }, { id: 'k2', blocks: [line('two', 'd')] }], { id: 'k' })], 'k', { op: 'insert', at: { end: 'k2' }, blocks: [line('new', 'n')] }],
  'a row': [prices(), 't', { op: 'table-row', id: 't', action: 'insert', after: 'r1', rowId: 'n' }],
  'a line that is said in a sound': [[audio('talk.mp3', { id: 'u', transcript: [line('Hello', 'u1')] })], 'u', { op: 'insert', at: { after: 'u1' }, blocks: [line('new', 'n')] }],
};

test('what someone put into a block, or took out of it, is not undone by one who writes that block anew without having seen it', () => {
  for (const [name, [blocks, id, op]] of Object.entries(HELD)) {
    for (const origin of [BEN, AGENT]) {
      const { source, go, doc } = opened(blocks);
      const { revision: base } = source.getState();
      const mine = { op: 'replace', id, blocks: [withWord(doc().blocks.find(block => block.id === id), 'mine')] };
      go(ANN, op);
      const before = doc();
      const { problems } = applyBatch(source, { batchId: 'late', origin, base, ops: [mine] });
      assert.deepEqual([problems.map(p => p.code), doc() === before], [['CHANGED_SINCE'], true], name);
    }
  }
});

/** `Plan for Monday` as `first` writes it, and `second`, who had not seen that; then with the first one taken back. */
const TITLES = [
  ['My Plan for Monday', 'Plan for Monday morning', 'My Plan for Monday morning', 'Plan for Monday morning'],
  ['Plan for Tuesday', 'My Plan for Monday', 'My Plan for Tuesday', 'My Plan for Monday'],
  ['Plan for Tuesday', 'Plan for Friday', null],
];

test('a title written by two at once has the words of both; where they are the same words, the second is told', () => {
  for (const [first, second, both, left] of TITLES) {
    for (const other of [BEN, AGENT]) {
      const source = createJinshuSource({ key: 'note', defaultDoc: createDocument({ title: 'Plan for Monday', blocks: [line('one', 'p')] }) });
      const { revision: base } = source.getState();
      const write = (batchId, origin, title) => applyBatch(source, { batchId, origin, base, ops: [{ op: 'set-meta', title }] });
      write('first', ANN, first);
      const { problems } = write('second', other, second);
      assert.deepEqual([problems.map(p => p.code), source.getState().doc.title], both ? [[], both] : [['CHANGED_SINCE'], first]);
      if (!both) continue;
      assert.deepEqual(source.undo('first').problems, []);
      assert.equal(source.getState().doc.title, left);
    }
  }
});

test('words an undo or redo brought back into the title stay when one who had not seen them writes it anew', () => {
  const { source, go, doc } = opened([line('text', 'p')]);
  const title = title => ({ op: 'set-meta', title });
  go(ANN, title('Plan'));
  go(ANN, title('Plan for May'));
  source.undo();
  const { revision } = source.getState();
  source.redo();
  go(ANN, edit('p', 'text', 'words'));
  applyBatch(source, { batchId: 'late', origin: AGENT, base: revision, ops: [title('Big Plan')] });
  assert.equal(doc().title, 'Big Plan for May');
});

test('a setting of the document written over one its author had not seen is not applied; another one is', () => {
  const settings = [{ op: 'set-meta', meta: { frontMatter: 'title: Mine' } }, { op: 'set-meta', lang: 'de' }];
  for (const first of settings) {
    for (const second of settings) {
      const { source, go, doc } = opened([line('one', 'p')]);
      const { revision: base } = source.getState();
      go(ANN, first);
      const before = doc();
      const { problems } = agentAs(source, AGENT).apply([{ ...second, ...(second.lang ? { lang: 'fr' } : { meta: { frontMatter: 'title: Another' } }) }], { base, mode: 'direct' });
      assert.deepEqual([problems.map(p => p.code), doc() === before], first === second ? [['CHANGED_SINCE'], true] : [[], false]);
    }
  }
});

test('an edit of a block or an item that is gone says so, not that it changed', () => {
  const { source, go } = opened([line('one', 'p'), ...abc()]);
  const { revision: base } = source.getState();
  go(ANN, { op: 'delete', id: 'p' }, items('ant', 'cat'));
  for (const id of ['p', 'bee']) {
    assert.deepEqual(agentAs(source, AGENT).apply([edit(id, 'one', 'two')], { base, mode: 'direct' }).problems.map(p => [p.code, p.id]), [['NOT_FOUND', id]]);
  }
});

test('a suggested word in other marks is all in those marks once accepted', () => {
  const { source, doc } = opened([line('one cat here', 'p')]);
  agentAs(source, AGENT).apply([edit('p', 'cat', '<b>cats</b>')], { base: source.getState().revision, mode: 'suggest' });
  source.answerSuggestion(suggestionsOf(source)[0].id, 'accept');
  assert.deepEqual(doc().blocks[0].runs, [{ text: 'one ' }, { text: 'cats', bold: true }, { text: ' here' }]);
});

test('marks someone put on their own words stay when equal words beside them are undone', () => {
  const { source, go, doc } = opened([line('red fox', 'p')]);
  go(ANN, text('p', 0, 0, 'red '));
  go(AGENT, { op: 'mark', target: { blockId: 'p' }, from: 4, to: 7, add: { link: 'https://example.org' } });
  assert.deepEqual(errorsIn(source.undo().problems), []);
  assert.deepEqual(doc().blocks[0].runs, [{ text: 'red', link: 'https://example.org' }, { text: ' fox' }]);
});

test('what was typed into an emptied document comes back with redo, step by step', () => {
  const { source, go, doc } = opened([line('old', 'p')]);
  go(ANN, { op: 'delete', id: 'p' });
  go(ANN, text(doc().blocks[0].id, 0, 0, 'new'));
  const typed = doc();
  for (const act of ['undo', 'undo']) assert.deepEqual(errorsIn(source[act]().problems), []);
  assert.deepEqual(doc().blocks.map(read), ['old']);
  for (const act of ['redo', 'redo']) assert.deepEqual(errorsIn(source[act]().problems), []);
  assert.deepEqual(doc(), typed);
});

test('one press of Undo passes over what someone else took out already, and it is still there when they take that back', () => {
  const { source, go, doc } = opened([line('one', 'p')]);
  go(ANN, text('p', 3, 3, ' two'));
  go(ANN, { op: 'insert', at: { after: 'p' }, blocks: [line('new', 'q')] });
  const gone = go(AGENT, { op: 'delete', id: 'q' });
  source.undo();
  assert.deepEqual(doc().blocks.map(read), ['one']);
  source.redo();
  assert.deepEqual(doc().blocks.map(read), ['one two']);
  source.undo(gone);
  assert.deepEqual(doc().blocks.map(read), ['one two', 'new']);
});

test('an agent with the id of a person has its own steps, and takes back only those', () => {
  const { source, go, doc } = opened([line('start', 'p')]);
  const twin = { ...AGENT, id: ANN.id };
  const step = go(twin, text('p', 0, 0, 'our '));
  go(ANN, text('p', 9, 9, ' today'));
  assert.deepEqual(errorsIn(agentAs(source, twin).undo(step).problems), []);
  assert.equal(read(doc().blocks[0]), 'start today');
});

for (const format of FORMATS) {
  test(`an upgrade belongs to neither writer (${format})`, async () => {
    const old = oldBadge();
    const future = { ...old, id: 'future', version: 3, attributes: { unknown: ['keep'] } };
    const before = line('Before', 'p');
    const update = attributes => ({ op: 'update', id: 'g', attributes });
    const replace = { op: 'replace', id: 'g', blocks: [{ ...old, version: 2, attributes: { name: 'May', size: 'small', color: 'blue' } }] };
    if (format === 'markdown') {
      const { source, doc } = opened([before], format, { registry });
      for (const block of [old, replace.blocks[0], future]) {
        const answer = source.apply([{ op: 'insert', blocks: [block], at: { end: 'doc' } }]);
        assert.equal(errorsIn(answer.problems)[0].code, block === future ? 'VERSION' : 'FORMAT');
        assert.deepEqual(doc().blocks, [before]);
        assert.equal(source.file().trim(), 'Before');
      }
      return;
    }
    for (const how of ['agent', 'person', 'undo-batch', 'undo', 'replace', 'suggest', 'draft']) {
      const device = new Map();
      const files = [];
      const stored = createDocument({ blocks: [before, quote([old], { id: 'q' }), ...(how === 'draft' ? [] : [future])] });
      const options = {
        load: async () => ({ doc: stored, version: 'v1' }),
        save: async ({ text }) => ({ status: 'saved', version: String(files.push(JSON.parse(text))) }),
        storage: { get: async k => structuredClone(device.get(k)), set: async (k, v) => void device.set(k, structuredClone(v)), delete: async k => void device.delete(k) },
      };
      if (how === 'draft') {
        const earlier = await createJinshuSources(() => options).open('note');
        assert.equal(earlier.apply([update({ label: 'July' })]).status, 'applied');
        await idle();
      }
      const source = await createJinshuSources(() => ({ ...options, storage: { ...options.storage }, registry })).open('note');
      await idle();
      const agent = agentAs(source, AGENT);
      const page = fakeChannel();
      serveOn(source, { role: 'editor' }, page);
      const initial = how === 'draft' ? 'July' : 'June';
      const block = doc => doc.blocks[1].blocks[0];
      const shown = () => block(upgradeDocument(source.getState().doc, registry)).attributes;
      const original = block(source.getState().doc);
      assert.equal(shown().name, initial);
      assert.equal(original.version, 1);
      if (how !== 'draft') assert.equal(agent.apply([{ ...update({ note: 'no' }), id: 'future' }], { base: source.getState().revision, mode: 'direct' }).problems[0].code, 'VERSION');
      assert.equal(source.apply([edit('p', 'Before', 'After')]).status, 'applied');
      assert.equal((await source.save()).status, 'saved');
      assert.deepEqual(block(files.at(-1)), original);
      const write = op => agent.apply([op], { base: source.getState().revision, mode: 'direct' });
      const pending = how === 'suggest' && agent.apply([update({ size: 'large' })], { base: source.getState().revision });
      const first = how === 'replace' ? replace : update(how === 'agent' ? { color: 'red' } : { name: 'May' });
      const step = how === 'person' ? source.apply([first], { by: 'person' }) : write(first);
      assert.equal(step.status, 'applied', how);
      assert.equal(shown().name, how === 'agent' ? initial : 'May');
      if (pending) {
        assert.equal(suggestionsOf(source)[0].status, 'pending');
        assert.equal(source.answerSuggestion(pending.suggestionId, 'accept').status, 'applied');
      }
      const note = update({ note: 'Friday' });
      assert.equal((how === 'person' ? write(note) : source.apply([note], { by: 'person' })).status, 'applied');
      if (how === 'agent') assert.equal(agent.undo(step.batchId).status, 'applied');
      else if (how.startsWith('undo')) page.emit({ t: 'history', action: how, batchId: step.batchId });
      else assert.equal(source.undo(step.batchId).status, 'applied');
      assert.deepEqual(shown(), { name: initial, color: 'blue', size: pending ? 'large' : 'small', note: 'Friday' }, how);
      assert.match(agent.read().markup, /Friday/);
      assert.equal((await source.save()).status, 'saved');
      assert.deepEqual(block(files.at(-1)), { ...old, version: 2, attributes: shown(), fallback: initial + ' Friday' });
      if (how !== 'draft') assert.deepEqual(files.at(-1).blocks[2], future);
      if (how !== 'agent') {
        assert.equal(source.redo().status, 'applied');
        assert.equal(shown().name, 'May');
        assert.equal(shown().note, 'Friday');
      }
      await page.close();
    }
    const { source, doc, go } = opened([old], format, { registry });
    assert.equal(source.apply([update({ size: 'small' })]).status, 'unchanged');
    assert.deepEqual(doc().blocks, [old]);
    go(ANN, update({ name: 'May' }));
    assert.equal(source.undo().status, 'applied');
    assert.deepEqual(doc().blocks, [old]);
    assert.equal(source.redo().status, 'applied');
    assert.equal(doc().blocks[0].attributes.name, 'May');

    const page = fakeChannel();
    serveOn(source, { role: 'editor' }, page);
    page.emit({ t: 'source', action: 'open' });
    const { session, sections: [section] } = page.sent.find(m => m.t === 'source' && m.answer === 'open');
    page.emit({ t: 'source', action: 'write', session, sections: [{ ...section, text: section.text + '\n\nMore' }] });
    page.emit({ t: 'source', action: 'apply', ask: 1 });
    assert.equal(page.sent.findLast(m => m.t === 'source').stopped.reason, 'lossy');
    assert.equal(doc().blocks[0].attributes.name, 'May');
    await page.close();
  });

  test(`an agent keeps the tick or the operation is refused (${format})`, async () => {
    for (const style of ['bullet', 'ordered']) {
      const other = list(style, [listItem('Next', { id: 'i1' })], { id: 'l' });
      const changed = { ...tasks(), style };
      const move = to => ({ op: 'move', id: 'tasks', to });
      for (const mode of ['direct', 'suggest']) for (const op of [
        ...[{ start: 'l' }, { end: 'l' }, { before: 'i1' }, { after: 'i1' }].map(move),
        { op: 'insert', at: { after: 'i1' }, blocks: [tasks()] },
        { op: 'insert', at: { end: 'l' }, markup: '<list style="task"><li checked="true">New</li></list>' },
      ]) {
        const inserting = op.op === 'insert';
        const { source, doc } = opened([...(inserting ? [] : [tasks()]), line('Gap', 'p'), other], format);
        const before = doc();
        const result = agentAs(source, AGENT).apply([op], { mode, base: source.getState().revision });
        assert.equal(result.status, mode === 'direct' ? 'applied' : 'suggested', JSON.stringify(result));
        if (mode === 'suggest') {
          assert.equal(doc(), before);
          assert.equal(source.answerSuggestion(result.suggestionId, 'accept').status, 'applied');
        }
        const task = doc().blocks.find(b => b.style === 'task');
        const next = doc().blocks.find(b => b.id === 'l');
        assert.deepEqual(read(next), ['Next']);
        assert.equal(doc().blocks.indexOf(task), op.to?.start || op.to?.before ? 1 : 2);
        assert.equal(task.items[0].checked, true);
        assert.equal(plainText(task.items[0].runs), op.markup ? 'New' : 'Done');
        assert.match(source.file(), format === 'json' ? /"checked":\s*true/ : /\[x\] (Done|New)/i);
        const after = doc();
        assert.equal(source.undo(source.getState().history.at(-1).batchId).status, 'applied');
        assert.deepEqual(doc(), before);
        assert.equal(source.redo().status, 'applied');
        assert.deepEqual(doc(), after);
      }
      for (const op of [
        { op: 'set-type', id: 'tasks', type: 'list', style },
        { op: 'update', id: 'tasks', attributes: { style } },
        { op: 'update', id: 'i1', attributes: { checked: true } },
        { op: 'replace', id: 'tasks', blocks: [changed] },
        { op: 'rewrite', blocks: [quote([changed])] },
      ]) {
        const { source, doc } = opened([tasks(), line('Gap', 'p'), other], format);
        const before = doc();
        const agent = agentAs(source, AGENT);
        agent.read();
        for (const mode of ['direct', 'suggest']) {
          const result = agent.apply([op], { mode });
          assert.equal(result.status, 'refused', JSON.stringify(op));
          assert.equal(errorsIn(result.problems)[0].code, 'INVALID');
          assert.match(errorsIn(result.problems)[0].message, /task list.*uncheck/i);
          assert.equal(doc(), before);
          assert.equal(doc().blocks[0].items[0].checked, true);
          assert.match(source.file(), format === 'json' ? /"checked":\s*true/ : /\[x\] Done/i);
          assert.deepEqual(source.getState().history, []);
        }
      }
      const { source, go, doc } = opened([tasks(), { ...other, style: 'task' }], format);
      const waiting = agentAs(source, AGENT).apply([move({ end: 'l' })], { base: source.getState().revision });
      go(ANN, { op: 'set-type', id: 'l', type: 'list', style });
      assert.equal(source.answerSuggestion(waiting.suggestionId, 'accept').status, 'applied');
      assert.deepEqual(doc().blocks.map(read), [['Next'], ['Done', 'Later']]);
      assert.equal(doc().blocks[1].items[0].checked, true);
    }
  });

  test(`a stale placement checks the heading over the gap (${format})`, () => {
    for (const origin of [ANN, AGENT]) for (const change of [
      edit('h', 'Costs', 'Income'), { op: 'set-type', id: 'q', type: 'heading', level: 2 }, edit('other', 'Other', 'Else'),
    ]) for (const id of ['section', 'p']) {
      const { source, doc, go } = opened([heading(2, 'Costs', { id: 'h' }), line('Income', 'q'), line('Here', 'place'), heading(2, 'Other', { id: 'other' }), heading(2, 'New', { id: 'section' }), line('Salary', 'p')], format);
      const { revision: base } = source.getState();
      go(BEN, change);
      const before = doc();
      const file = source.file();
      const res = applyBatch(source, { origin, base, batchId: 'late', ops: [{ op: 'move', id, to: { before: 'place' } }] });
      if (change.id === 'other') assert.equal(res.status, 'applied');
      else {
        assert.equal(res.problems[0]?.code, 'CHANGED_SINCE', id);
        assert.equal(doc(), before);
        assert.equal(source.file(), file);
        assert.deepEqual(doc().blocks.map(read).slice(-2), ['New', 'Salary']);
      }
    }
  });
}

// ---------------------------------------------------------------------------
// Any session
// ---------------------------------------------------------------------------

const SEEDS = Number(process.env.JINSHU_PROPERTY_SEEDS ?? 200);
const STEPS = 40;

function randomOf(seed) {
  let a = Math.imul(seed, 0x9e3779b9) >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = Math.imul(a ^ (a >>> 15), a | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const WORD = /w\d+/g;
const wordsIn = runs => runs.map(run => run.text ?? ` ${run.math} `).join('').match(WORD) ?? [];

/** The text of a field with one character for each formula, as offsets count. */
const textOf = runs => runs.map(run => run.text ?? '\uFFFC').join('');

/** Every block and item of a document, with the ids it is in. */
const linesIn = (blocks, inside = []) => blocks.flatMap(block => [
  { block, inside },
  ...linesIn([...(block.items ?? []), ...(block.blocks ?? []), ...(block.columns ?? []).flatMap(column => column.blocks), ...(block.transcript ?? [])], [...inside, block.id]),
]);

/** All that holds blocks, items or rows. */
const holdersIn = ({ blocks }) => linesIn(blocks).flatMap(({ block }) => [...(block.type !== undefined && !block.blocks && !block.items && !block.columns && !block.rows && !block.transcript ? [] : [block]), ...(block.columns ?? [])]);

/** `block` with one more word in the first text in it. */
function withWord(block, word) {
  let isIn = false;
  return JSON.parse(JSON.stringify(block), (key, value) => {
    if (key !== 'runs' || isIn) return value;
    isIn = true;
    return [...value, { text: ` ${word}` }];
  });
}

/** Every field of a document; code and a sound's title hold plain text. */
const fieldsIn = ({ blocks }) => linesIn(blocks).flatMap(({ block }) => [
  ...(block.runs ? [{ target: { blockId: block.id }, runs: block.runs, kind: block.type ?? 'item' }] : []),
  ...['title', 'summary', 'caption', 'code'].filter(name => block[name] !== undefined).map(name => ({
    target: { blockId: block.id, field: name },
    runs: typeof block[name] === 'string' ? [{ text: block[name] }] : block[name],
    kind: typeof block[name] === 'string' ? 'plain' : name,
  })),
  ...(block.rows ?? []).flatMap(row => row.cells.map((c, i) => ({ target: { blockId: block.id, field: { cell: [row.id, i] } }, runs: c.runs, kind: 'cell' }))),
]);

/** The words a block holds outside its fields. */
const settingsIn = ({ alt = '', latex = '', attributes }) => `${alt} ${latex} ${JSON.stringify(attributes ?? '')}`.match(WORD) ?? [];

const wordsOf = doc => [
  ...(doc.title?.match(WORD) ?? []),
  ...(doc.meta?.frontMatter?.match(WORD) ?? []),
  ...fieldsIn(doc).flatMap(field => wordsIn(field.runs)),
  ...linesIn(upgradeDocument(doc, registry).blocks).flatMap(({ block }) => settingsIn(block)),
];

/** Each word that is a link, or in italics, as a whole: `word link` with where it leads, `word italic`. */
const marksOf = doc => new Map(fieldsIn(doc).flatMap(({ runs }) => ['link', 'italic'].flatMap(name => {
  const byLetter = runs.flatMap(run => Array.from(run.math === undefined ? run.text : ' ', () => run[name]));
  return [...textOf(runs).matchAll(WORD)].flatMap(({ 0: word, index }) => {
    const [value, ...others] = new Set(byLetter.slice(index, index + word.length));
    return value && others.length === 0 ? [[`${word} ${name}`, value]] : [];
  });
})));

/** The document, with an item that no longer holds blocks as one that never did. */
const plain = doc => JSON.parse(JSON.stringify(doc), (_, value) => (value?.runs && value.blocks?.length === 0 ? (({ blocks: _none, ...rest }) => rest)(value) : value));

/** What each block stands in: the block around it, or the last heading before it there; all are of one level. */
const homesOf = ({ blocks }) => {
  const homes = new Map();
  const walk = (all, holder) => all.reduce((over, block) => {
    homes.set(block.id, block.type === 'heading' ? holder : over);
    walk(block.blocks ?? [], block.id);
    for (const part of [...(block.items ?? []), ...(block.columns ?? [])]) walk(part.blocks ?? [], part.id);
    return block.type === 'heading' ? block.id : over;
  }, holder);
  walk(blocks, 'doc');
  return homes;
};

/** Where `word` stands in `runs`, a formula with only that word included. */
function spotOf(runs, word) {
  const at = textOf(runs).search(new RegExp(`${word}(?!\\d)`));
  if (at >= 0) return [at, at + word.length];
  const before = textOf(runs.slice(0, runs.findIndex(run => run.math === word))).length;
  return [before, before + 1];
}

/**
 * One session: people and an agent write words that are each there once, and change blocks, lists and tables; the agent
 * suggests, the person settles that, takes stored versions and starts the app again; steps are undone and redone in any
 * order. A word is there when the step that wrote it counts and none that counts took it out. `isRich` has every kind of
 * block that holds words.
 */
async function runSession(seed, format, isRich) {
  const rand = randomOf(seed);
  const below = n => Math.floor(rand() * n);
  const pick = all => all[below(all.length)];
  let [count, made] = [0, 0];
  const word = () => `w${++count}`;
  const words = n => Array.from({ length: n }, word).join(' ');
  let ids = 0;
  const id = () => `n${++ids}`;

  /** The stored document: as it was read last, and as another device has written it. */
  let [file, stored] = [];
  const drafts = new Map();
  const options = {
    registry,
    save: async () => ({ status: 'conflict', remoteVersion: (file = { doc: stored, version: `v${count}` }).version, remoteDoc: stored }),
    ...(isRich ? { format, largeAgentEdits: 'direct', load: async () => file, storage: { get: async key => structuredClone(drafts.get(key)), set: async (key, value) => void drafts.set(key, structuredClone(value)), delete: async key => void drafts.delete(key) } } : {}),
  };
  const open = async () => {
    const own = await createJinshuSources(() => options).open('note');
    await idle();
    return own;
  };
  const blocks = [
    heading(2, words(3), { id: 'h' }),
    line(words(5), 'p1'),
    heading(2, words(1), { id: 'h2' }),
    line(words(5), 'p2'),
    list('bullet', [1, 2, 3].map(i => listItem(words(2), { id: `i${i}` })), { id: 'l' }),
    table(tableRow([word(), word(), word()], { id: 'r0' }), [1, 2, 3].map(i => tableRow([word(), word(), word()], { id: `r${i}` })), { id: 't' }),
    quote([line(words(3), 'q1')], { id: 'q' }),
    ...(!isRich && seed % 8 < 2 ? [tasks()] : []),
    ...(isRich ? [
      list('ordered', [listItem(words(1), { id: 'j1', blocks: [line(words(2), 'j2'), list('bullet', [listItem(words(1), { id: 'j4' }), listItem(words(1), { id: 'j5' })], { id: 'j3' })] })], { id: 'j' }),
      paragraph([{ text: `${word()} ` }, inlineMath(word()), { text: ` ${word()}` }], { id: 'f' }),
      mathBlock(word(), { id: 'm' }),
      callout('info', [line(words(2), 'c1')], { id: 'c', ...(format === 'json' ? { title: words(2) } : {}) }),
      codeBlock(words(3), { id: 'x' }),
      image('shore.jpg', { id: 'v', alt: word(), ...(format === 'json' ? { caption: words(2) } : {}) }),
    ] : []),
    ...(isRich && format === 'json' ? [
      details(words(2), [line(words(2), 'd1')], { id: 'd' }),
      columns([{ id: 'k1', blocks: [line(words(2), 'k2')] }, { id: 'k3', blocks: [line(words(2), 'k4')] }], { id: 'k' }),
      audio('talk.mp3', { id: 'u', title: words(2), transcript: [line(words(2), 'u1')] }),
      oldBadge(word(), word()),
    ] : []),
  ];
  file = { doc: createDocument({ blocks }), version: 'v0' };
  let source = isRich ? await open() : opened(blocks, format, options).source;
  const doc = () => source.getState().doc;
  let start = doc();
  const log = [];
  const at = what => `seed ${seed} ${format}: ${what}\n${log.slice(-12).join('\n')}`;
  /** Each step: the words it wrote and took out, the block it moved and those it put in. */
  const steps = new Map();
  /** The heading each word in a table was written under. */
  const under = new Map();
  /** The words there were at each revision, of earlier runs too, and the document. */
  const seen = new Map();
  /** What someone had read who writes at `base`. */
  const readAt = base => seen.get(base)?.doc ?? doc();
  /** The last ops that would do nothing again, and the block that was moved last. */
  let [again, moved] = [null, null];

  const spaceIn = runs => {
    const plain = textOf(runs);
    return pick([0, plain.length, ...[...plain.matchAll(/ /g)].map(m => m.index)]);
  };

  const removable = () => linesIn(doc().blocks).filter(({ block }) => block.type);
  const lineAbove = (all, i) => i > 0 && [all[i - 1], all[i]].every(each => each.type === 'paragraph' || each.type === 'heading');
  const KINDS = {
    type() {
      const { target, runs, kind } = pick(fieldsIn(doc()));
      const at = spaceIn(runs);
      const typed = text(target.blockId, at, at, ` ${words(1 + below(2))} `, target.field);
      return [isRich && kind !== 'plain' && rand() < 0.15 ? { ...typed, insert: [inlineMath(word())] } : typed];
    },
    // As the page sends it: the whole field, with one or two words changed or taken out.
    reword() {
      const { target, runs } = pick(fieldsIn(doc()).filter(f => wordsIn(f.runs).length > 0));
      const plain = textOf(runs);
      // Two that were joined read as one word.
      if (/\dw/.test(plain) || runs.some(run => run.math !== undefined)) {
        const [from, to] = spotOf(runs, pick(wordsIn(runs)));
        return [text(target.blockId, from, to, rand() < 0.3 ? '' : word(), target.field)];
      }
      const now = [pick(wordsIn(runs)), pick(wordsIn(runs))].reduce((all, old) => all.replace(new RegExp(`${old}(?!\\d)`), rand() < 0.3 ? '' : word()), plain);
      return [text(target.blockId, 0, plain.length, now, target.field)];
    },
    retitle(base) {
      const { title = '' } = readAt(base);
      const [old] = wordsIn([{ text: title }]);
      const at = spaceIn([{ text: title }]);
      return [{ op: 'set-meta', title: old && rand() < 0.4 ? title.replace(old, word()) : `${title.slice(0, at)} ${word()} ${title.slice(at)}` }];
    },
    mark() {
      const { target, runs } = pick(fieldsIn(doc()).filter(f => f.kind !== 'plain' && textOf(f.runs).length > 0));
      const { length } = textOf(runs);
      const from = below(length);
      return [{ op: 'mark', target, from, to: from + 1 + below(length - from), add: { italic: true } }];
    },
    // Values put across the cells of a row, as a paste is.
    cells() {
      const row = pick(doc().blocks.find(b => b.id === 't')?.rows.slice(1) ?? []);
      return row ? row.cells.slice(below(row.cells.length)).map(c => text('t', 0, textOf(c.runs).length, word(), cell(row.id, row.cells.indexOf(c)))) : null;
    },
    // What the last one did already, or a column to where it is.
    again() {
      const width = doc().blocks.find(b => b.id === 't')?.rows[0].cells.length;
      const index = below(width ?? 1);
      return width && rand() < 0.3 ? [{ op: 'table-column', id: 't', action: 'move', index, toIndex: index }] : again;
    },
    header() {
      const own = doc().blocks.find(b => b.id === 't')?.rows[0];
      if (!own) return null;
      const index = below(own.cells.length);
      return [text('t', 0, textOf(own.cells[index].runs).length, word(), cell(own.id, index))];
    },
    front: () => [{ op: 'set-meta', meta: { frontMatter: `title: ${word()}` } }],
    behind: () => (homesOf(doc()).has(moved) ? [{ op: 'insert', at: { after: moved }, blocks: [line(words(2), id())] }] : null),
    link() {
      const { target, runs } = pick(fieldsIn(doc()).filter(f => f.kind !== 'plain' && wordsIn(f.runs).length > 0));
      const [from, to] = spotOf(runs, pick(wordsIn(runs)));
      return [{ op: 'mark', target, from, to, add: { link: `https://example.org/${id()}` } }];
    },
    split() {
      const { target, runs } = pick(fieldsIn(doc()).filter(f => f.kind === 'paragraph' || f.kind === 'heading')) ?? {};
      return target && [{ op: 'split', id: target.blockId, at: spaceIn(runs), newId: id() }];
    },
    // Enter and Backspace as the page sends them.
    enter() {
      const { target, runs = [] } = pick(fieldsIn(doc()).filter(f => f.kind === 'paragraph')) ?? {};
      if (!target) return null;
      const at = spaceIn(runs);
      const { length } = textOf(runs);
      const [head, tail] = splitInlinesAt(runs, at);
      return [{ ...text(target.blockId, 0, length), insert: head }, { op: 'insert', at: { after: target.blockId }, blocks: [paragraph(tail, { id: id() })] }];
    },
    backspace() {
      const all = doc().blocks;
      const found = all.findIndex((_, i) => lineAbove(all, i));
      if (found < 0) return null;
      const end = textOf(all[found - 1].runs).length;
      return [{ ...text(all[found - 1].id, end, end), insert: all[found].runs }, { op: 'delete', id: all[found].id }];
    },
    merge() {
      const all = doc().blocks;
      const found = all.findIndex((_, i) => lineAbove(all, i));
      return found < 0 ? null : [{ op: 'merge', id: all[found].id }];
    },
    move() {
      const [a, b] = [pick(removable()), pick(removable())];
      return a.block === b.block || b.inside.includes(a.block.id) ? null : [{ op: 'move', id: a.block.id, to: { [pick(['before', 'after'])]: b.block.id } }];
    },
    // Into a list, a quote, a column and all else that holds blocks, and out of one into another.
    fill() {
      const { block } = pick(linesIn(doc().blocks).filter(each => each.inside.length > 0)) ?? {};
      if (!block) return null;
      const holder = pick(holdersIn(doc()));
      const to = { [pick(['start', 'end'])]: holder.id };
      if (rand() < 0.4) return block.type && block.id !== holder.id ? [{ op: 'move', id: block.id, to }] : null;
      return holder.type === 'list' || !block.type
        ? [{ op: 'insert', at: holder.type === 'list' ? to : { after: block.id }, blocks: [list('bullet', [listItem(words(1), { id: id() })], { id: id() })] }]
        : [{ op: 'insert', at: to, blocks: Array.from({ length: 1 + below(4) }, () => line(words(1), id())) }];
    },
    // What holds others, written anew from what its writer had read.
    whole(base) {
      const holder = pick(holdersIn(readAt(base)).filter(each => each.type));
      return holder && [{ op: 'replace', id: holder.id, blocks: [withWord(holder, word())] }];
    },
    part() {
      const all = doc().blocks;
      const at = { [pick(['before', 'after'])]: pick(all).id };
      const heads = all.filter(b => b.type === 'heading');
      return heads.length > 0 && rand() < 0.6 ? [{ op: 'move', id: pick(heads).id, to: at }] : [{ op: 'insert', at, blocks: [heading(2, word(), { id: id() })] }];
    },
    insert: () => [{ op: 'insert', at: { after: pick(removable()).block.id }, blocks: Array.from({ length: 1 + below(4) }, () => line(words(3), id())) }],
    paste() {
      const { target: { blockId } = {}, runs } = pick(fieldsIn(doc()).filter(f => f.kind === 'paragraph')) ?? {};
      return blockId && [{ op: 'replace', id: blockId, blocks: [paragraph([...runs, { text: ` ${word()} ` }], { id: blockId }), line(words(2), id())] }];
    },
    remove: () => (doc().blocks.length < 4 ? null : [{ op: 'delete', id: pick(removable()).block.id }]),
    turn() {
      const lines = doc().blocks.filter(b => b.type === 'paragraph');
      return lines.length === 0 ? null : [{ op: 'set-type', id: pick(lines).id, childId: id(), ...pick([{ type: 'quote' }, { type: 'heading', level: 2 }, { type: 'list', style: 'bullet' }, ...(isRich ? [{ type: 'callout', tone: 'tip' }, { type: 'code' }] : [])]) }];
    },
    items() {
      const own = doc().blocks.find(b => b.id === 'l');
      if (!own) return null;
      const next = [...own.items];
      const roll = rand();
      if (roll < 0.4) next.splice(below(next.length + 1), 0, listItem(words(1), { id: id() }));
      else if (roll < 0.6 && next.length > 1) next.splice(below(next.length), 1);
      else next.splice(below(next.length), 0, ...next.splice(below(next.length), 1));
      return [{ op: 'replace', id: 'l', blocks: [{ ...own, items: next }] }];
    },
    rows() {
      const own = doc().blocks.find(b => b.id === 't');
      if (!own || own.rows.length < 2) return null;
      const [row, other] = [0, 0].map(() => own.rows[1 + below(own.rows.length - 1)].id);
      const roll = rand();
      if (roll < 0.35) return [{ op: 'table-row', id: 't', action: 'insert', after: row, rowId: id(), cells: own.rows[0].cells.map(() => ({ runs: [{ text: word() }] })) }];
      if (roll < 0.55) return own.rows.length < 3 ? null : [{ op: 'table-row', id: 't', action: 'delete', rowId: row }];
      return row === other ? null : [{ op: 'table-row', id: 't', action: 'move', rowId: row, before: other }];
    },
    columns() {
      const own = doc().blocks.find(b => b.id === 't');
      if (!own) return null;
      const width = own.rows[0].cells.length;
      const [index, toIndex] = [below(width), below(width)];
      const roll = rand();
      if (roll < 0.35) return [{ op: 'table-column', id: 't', action: 'insert', index, header: [{ text: word() }] }];
      if (roll < 0.55) return width < 2 ? null : [{ op: 'table-column', id: 't', action: 'delete', index }];
      return index === toIndex ? null : [{ op: 'table-column', id: 't', action: 'move', index, toIndex }];
    },
  };

  const RICH = {
    setting() {
      const own = pick(linesIn(doc().blocks).map(each => each.block).filter(b => b.alt !== undefined || b.latex !== undefined || b.attributes));
      if (!own) return null;
      const attributes = own.attributes ? pick([{ name: word() }, { color: word() }, { note: word() }]) : { [own.latex !== undefined ? 'latex' : 'alt']: word() };
      return [{ op: 'update', id: own.id, attributes }];
    },
    rewrite: () => [{ op: 'rewrite', markup: documentToMarkup(changed(), { registry }) }],
  };

  /** The document as someone would hand it back: a block moved, one gone, a word changed. */
  function changed() {
    const now = doc();
    const blocks = [...now.blocks];
    if (rand() < 0.5) blocks.splice(below(blocks.length), 0, ...blocks.splice(below(blocks.length), 1));
    if (rand() < 0.3 && blocks.length > 4) blocks.splice(below(blocks.length), 1);
    const at = blocks.findIndex(b => b.type === 'paragraph' && b.runs.length === 1);
    if (at >= 0) blocks[at] = { ...blocks[at], runs: [{ ...blocks[at].runs[0], text: `${blocks[at].runs[0].text} ${word()}` }] };
    return { ...now, blocks };
  }

  /** By waiting suggestion: the words it is to write and those it is to take out. */
  const asked = new Map();
  const SUGGESTED = {
    word() {
      const { target, runs } = pick(fieldsIn(doc()).filter(f => wordsIn(f.runs).length > 0));
      const [old, now] = [pick(wordsIn(runs)), word()];
      const [from, to] = spotOf(runs, old);
      return { ops: [text(target.blockId, from, to, now, target.field)], wrote: [now], took: [old] };
    },
    title() {
      const now = word();
      return { ops: [{ op: 'set-meta', title: now }], wrote: [now], took: doc().title?.match(WORD) ?? [] };
    },
    column() {
      const own = doc().blocks.find(b => b.id === 't');
      const now = word();
      return own && { ops: [{ op: 'table-column', id: 't', action: 'insert', index: below(own.rows[0].cells.length), header: [{ text: now }] }], wrote: [now], took: [] };
    },
    front() {
      const now = word();
      return { ops: [{ op: 'set-meta', meta: { frontMatter: `title: ${now}` } }], wrote: [now], took: doc().meta?.frontMatter?.match(WORD) ?? [] };
    },
    block() {
      const now = word();
      return { ops: [{ op: 'insert', at: { after: pick(doc().blocks).id }, blocks: [line(now, id())] }], wrote: [now], took: [] };
    },
    badge() {
      const own = upgradeDocument(doc(), registry).blocks.find(b => b.id === 'g');
      const now = word();
      return own && { ops: [{ op: 'update', id: 'g', attributes: { name: now } }], wrote: [now], took: [own.attributes.name] };
    },
  };

  /** The field the last step was typed in; null when it was anything else. */
  let typedIn = null;
  let typedStep;
  /** What a page with that field sends. */
  function typeOnPage(batch, goesOn) {
    const page = fakeChannel();
    serveOn(source, { doc: 'note', role: 'editor' }, page);
    page.sent.length = 0;
    page.emit({ t: 'ops', batch, goesOn });
    page.close();
    return page.sent.find(msg => msg.t === 'reject')?.problems ?? [];
  }

  /** Applies a step; false for one that changes nothing, or that the document cannot take, such as a list's last item going. */
  function lands(kind, origin, ops, base = source.getState().revision) {
    const [before, was] = [doc(), source.getState()];
    const batch = { batchId: `b${++made}`, origin, base, ops };
    const field = kind === 'type' && origin === ANN && rand() < 0.7 ? JSON.stringify(ops[0].target) : null;
    const problems = field === null ? applyBatch(source, batch).problems : typeOnPage(batch, field === typedIn ? typedStep : undefined);
    log.push(`${origin.id} ${kind} b${made} ${JSON.stringify(ops)} ${errorsIn(problems)[0]?.message ?? 'ok'}`);
    if (!isDeepStrictEqual(doc(), before)) {
      const isNew = source.getState().history.at(-1).batchId === batch.batchId;
      assert.ok(isNew || (field !== null && field === typedIn), at(`${kind}: it went into the step before it`));
      typedIn = field;
      typedStep = source.getState().history.at(-1).batchId;
      const [had, has] = [seen.get(base)?.words, new Set(wordsOf(doc()))];
      assert.deepEqual(wordsOf(before).filter(each => !has.has(each) && had && !had.has(each)), [], at(`${kind}: took out words written after its base, ${base}`));
      if (ops[0].op === 'move' && base !== was.revision) {
        const [beside] = Object.values(ops[0].to);
        const [read, found] = [readAt(base), before].map(d => {
          const home = homesOf(d).get(beside);
          const head = linesIn(d.blocks).find(({ block }) => block.id === home && block.type === 'heading');
          return head ? home + ' ' + plainText(head.block.runs) : home;
        });
        assert.equal(found, read, at(`${kind}: moved beside ${beside}, which had gone from ${read} to ${found}`));
      }
      if (kind === 'mark' || kind === 'link' || kind === 'move' || kind === 'front') again = ops;
      if (kind === 'move' || kind === 'part') moved = ops[0].id ?? ops[0].blocks[0].id;
      return true;
    }
    assert.equal(doc(), before, at(`${kind}: nothing changed, yet it is another document`));
    assert.deepEqual([source.getState().history.length, source.getState().canRedo], [was.history.length, was.canRedo], at(`${kind}: nothing changed, yet it is a step`));
    return false;
  }

  /** Notes what the last step of the history did, from the document `before` it. */
  function note(before, [op] = []) {
    const [had, has] = [before, doc()].map(d => new Set(wordsOf(d)));
    const [wrote, took] = [[...has].filter(w => !had.has(w)), [...had].filter(w => !has.has(w))];
    const [bore, bears] = [before, doc()].map(marksOf);
    const marksIn = (all, others, there) => [...all].filter(([mark, value]) => there.has(mark.split(' ')[0]) && others.get(mark) !== value);
    const [marked, unmarked] = [marksIn(bears, bore, had), marksIn(bore, bears, has)];
    // Typing right after typing in that field goes on with its step.
    const step = source.getState().history.at(-1).batchId;
    const own = steps.get(step) ?? { wrote: [], took: [], marked: [], unmarked: [] };
    steps.set(step, {
      wrote: [...own.wrote, ...wrote],
      took: [...own.took, ...took],
      marked: [...own.marked, ...marked],
      unmarked: [...own.unmarked, ...unmarked],
      ...(op?.op === 'move' ? { moved: op.id } : op?.op === 'insert' ? { put: op.blocks[0].id } : {}),
    });
    const grid = doc().blocks.find(b => b.id === 't')?.rows;
    for (const row of grid?.slice(1) ?? []) row.cells.forEach((c, i) => {
      const [head] = wordsIn(grid[0].cells[i].runs);
      for (const each of wordsIn(c.runs)) if (head && !under.has(each)) under.set(each, head);
    });
    return { wrote, took };
  }

  /** One turn of the agent's suggestions or of the stored document; false when there was nothing to do. */
  async function settle() {
    const before = doc();
    const waiting = suggestionsOf(source);
    const roll = rand();
    if (roll < 0.06) {
      await idle();
      const { now } = Date;
      if (rand() < 0.5) Date.now = () => now() - 3_600_000;
      source = await open().finally(() => (Date.now = now));
      log.push('restart');
      assert.deepEqual([doc(), suggestionsOf(source).map(s => s.id)], [before, waiting.map(s => s.id)], at('restart'));
      start = doc();
      for (const all of [steps, under]) all.clear();
      check('restart');
    } else if (roll < 0.45) {
      const kind = pick(Object.keys(SUGGESTED));
      const found = SUGGESTED[kind]();
      if (!found) return;
      const res = agentAs(source, AGENT).apply(found.ops, { base: source.getState().revision, mode: 'suggest' });
      log.push(`suggest ${kind} ${JSON.stringify(found.ops)} ${res.problems[0]?.message ?? 'ok'}`);
      if (res.suggestionId) asked.set(res.suggestionId, found);
      assert.equal(doc(), before, at('a suggestion changed the document'));
    } else if (roll < 0.9) {
      if (waiting.length === 0) return;
      const { id: own } = pick(waiting);
      const decision = rand() < 0.8 ? 'accept' : 'reject';
      const res = source.answerSuggestion(own, decision);
      log.push(`${decision} ${own} ${JSON.stringify(asked.get(own).ops)} ${res.problems[0]?.message ?? 'ok'}`);
      if (decision === 'reject' || errorsIn(res.problems).length > 0) {
        assert.equal(doc(), before, at(`${decision}: something changed`));
        if (decision === 'reject') steps.set(source.getState().history.at(-1).batchId, { wrote: [], took: [], marked: [], unmarked: [] });
        else declined += 1;
        return;
      }
      accepted += 1;
      const { wrote, took } = note(before);
      const { wrote: toWrite, took: toTake } = asked.get(own);
      assert.deepEqual([wrote.toSorted(), took.toSorted()], [toWrite.toSorted(), toTake.toSorted()], at('accepted, it did not do what it said'));
      check(decision);
    } else {
      stored = changed();
      if (!lands('retitle', ANN, [{ op: 'set-meta', title: word() }])) return;
      note(before);
      const mine = doc();
      await source.save();
      await settleConflict(source, 'theirs');
      log.push(`take the stored version ${JSON.stringify(stored.blocks.map(b => b.id))}`);
      if (doc() !== mine) note(mine);
      check('take the stored version');
    }
  }

  const check = what => {
    const now = doc();
    assert.deepEqual(errorsIn(checkDocument(now)), [], at(what));
    const there = wordsOf(now);
    assert.equal(new Set(there).size, there.length, at(`${what}: a word is there twice`));
    const counts = new Set(source.getState().history.filter(entry => !entry.undone).map(entry => entry.batchId));
    const due = new Map(wordsOf(start).map(each => [each, true]));
    const marks = new Map();
    for (const [batchId, step] of steps) {
      const isOn = counts.has(batchId);
      for (const each of step.wrote) due.set(each, isOn || due.get(each) === true);
      if (!isOn) continue;
      for (const each of step.took) due.set(each, false);
      for (const [mark] of step.unmarked) marks.delete(mark);
      for (const [mark, value] of step.marked) marks.set(mark, value);
    }
    for (const [each, isDue] of due) {
      assert.equal(there.includes(each), isDue, at(`${what}: ${each} ${isDue ? 'is gone, and nobody took it out' : 'is there again'}`));
    }
    const bears = marksOf(now);
    for (const [mark, value] of marks) {
      const [each, name] = mark.split(' ');
      if (there.includes(each)) assert.equal(bears.get(mark), value, at(`${what}: ${each} lost its ${name}`));
    }
    seen.set(source.getState().revision, { words: new Set(there), doc: now });
    const grid = now.blocks.find(b => b.id === 't')?.rows.map(row => row.cells.map(c => wordsIn(c.runs)));
    for (const [each, head] of grid ? under : []) {
      const [a, b] = [each, head].map(w => grid.map(row => row.findIndex(c => c.includes(w))).find(i => i >= 0));
      if (a !== undefined && b !== undefined) assert.equal(a, b, at(`${what}: ${each} left the column of ${head}`));
    }
  };

  /** After step `own` was undone or redone: what others put in place since is there still, and under the name it was written under. */
  const checkPlaces = (own, before, what) => {
    const all = [...steps.keys()];
    const counts = new Set(source.getState().history.filter(entry => !entry.undone).map(entry => entry.batchId));
    const since = all.slice(all.indexOf(own) + 1).filter(batchId => counts.has(batchId)).map(batchId => steps.get(batchId));
    const step = steps.get(own);
    const [was, now] = [before, doc()].map(homesOf);
    for (const { put } of since) {
      if (!was.has(put) || !now.has(put)) continue;
      assert.equal(now.get(put), was.get(put), at(`${what}: ${put} went along to another part`));
    }
    const headsOf = d => {
      const [head, ...rows] = d.blocks.find(b => b.id === 't')?.rows ?? [];
      return new Map(rows.flatMap(row => row.cells.flatMap((c, i) => wordsIn(c.runs).map(each => [each, wordsIn(head.cells[i].runs)]))));
    };
    const [had, has] = [before, doc()].map(headsOf);
    for (const each of since.flatMap(({ wrote }) => wrote)) {
      const lost = (had.get(each) ?? []).filter(name => step?.wrote.includes(name) && has.has(each) && !has.get(each).includes(name));
      assert.deepEqual(lost, [], at(`${what}: ${each} was written under ${lost}`));
    }
  };

  let [refused, accepted, declined] = [0, 0, 0];
  check('start');
  if (isRich && format === 'json') {
    const writers = pick([[AGENT, ANN], [BEN, AGENT]]);
    for (const [i, key] of pick([['name', 'note'], ['size', 'color'], ['color', 'note']]).entries()) {
      const before = doc();
      const ops = [{ op: 'update', id: 'g', attributes: { [key]: word() } }];
      assert.ok(lands('badge', writers[i], ops));
      note(before, ops);
      check('badge');
    }
    const first = pick([...steps.keys()]);
    assert.equal(source.undo(first).status, 'applied', at('undo a badge field'));
    check('undo a badge field');
    assert.equal(source.redo().status, 'applied', at('redo a badge field'));
    check('redo a badge field');
  }
  const kinds = isRich ? { ...KINDS, ...RICH } : KINDS;
  for (let n = 0; n < STEPS; n++) {
    if (!isRich && seed % 8 < 2 && rand() < 0.1 && doc().blocks.some(b => b.id === 'tasks' && b.items?.some(item => item.checked))) {
      const op = moveTasks(pick);
      const before = doc();
      if (lands('move', AGENT, [op])) {
        note(before, [op]);
        check('move tasks');
      }
      assert.ok(keepsTicks(before, doc()), at(JSON.stringify(op)));
      continue;
    }
    if (isRich && rand() < 0.2) {
      await settle();
      continue;
    }
    if (rand() < 0.6 || steps.size === 0) {
      const kind = pick([...Object.keys(kinds), 'type', 'type', 'reword', 'reword']);
      const origin = pick([ANN, ANN, BEN, AGENT]);
      const base = rand() < (kind === 'move' ? 0.6 : origin === AGENT ? 0.3 : 0) ? pick([...seen.keys()].slice(-6)) : source.getState().revision;
      const ops = kinds[kind](base);
      if (!ops) continue;
      const before = doc();
      if (!lands(kind, origin, ops, base)) continue;
      note(before, ops);
      check(kind);
      if (rand() < 0.2 && source.getState().history.at(-1).batchId === `b${made}`) {
        const after = doc();
        assert.deepEqual(errorsIn(source.undo(`b${made}`).problems), [], at(`undo ${kind} at once`));
        assert.deepEqual(plain(doc()), plain(before), at(`${kind} undone at once is not what was`));
        assert.deepEqual(errorsIn(source.redo().problems), [], at(`redo ${kind} at once`));
        assert.deepEqual(plain(doc()), plain(after), at(`${kind} undone and redone is not what it was`));
        typedIn = null;
        check(`${kind}, undone and redone`);
      }
      continue;
    }
    const before = doc();
    const { history } = source.getState();
    const live = history.filter(entry => !entry.undone);
    const own = pick(live);
    const roll = rand();
    const res = roll < 0.35 ? source.undo() : roll < 0.7 && own ? (own.origin.kind === 'agent' && rand() < 0.5 ? agentAs(source, own.origin).undo(own.batchId) : source.undo(own.batchId)) : source.redo();
    const what = `${roll < 0.7 ? 'undo' : 'redo'} ${res.batchId}`;
    log.push(`${what} ${res.problems[0]?.message ?? 'ok'}`);
    // With all before it still there, and nothing after it, the last step a person made is the one to go.
    const last = history.findLastIndex(entry => !entry.undone);
    if (roll < 0.35 && last >= 0 && history[last].origin.kind === 'person' && history.slice(0, last).every(entry => !entry.undone)) assert.equal(res.batchId, history[last].batchId, at(what));
    if (errorsIn(res.problems).length > 0) {
      assert.equal(doc(), before, at(`${what}: refused, yet something changed`));
      if (!res.batchId) continue;
      refused += 1;
      // Forced, only the steps in its way give way, and redo puts everything back.
      if (own && roll < 0.7 && res.changedBy) {
        assert.deepEqual(errorsIn(source.undo(res.batchId, { includeLaterEdits: true }).problems), [], at(`${what} forced`));
        assert.deepEqual(errorsIn(source.redo().problems), [], at(`${what} forced, then redo`));
        assert.deepEqual(plain(doc()), plain(before), at(`${what} forced, then redo is not what was`));
      }
      continue;
    }
    check(what);
    checkPlaces(res.batchId, before, what);
  }

  const end = doc();
  const live = source.getState().history.filter(entry => !entry.undone).map(entry => entry.batchId).reverse();
  for (const batchId of live) {
    assert.deepEqual(errorsIn(source.undo(batchId).problems), [], at(`undo ${batchId}, the last that counts`));
    check(`undo ${batchId} at the end`);
  }
  assert.deepEqual(plain(doc()), plain(start), at('with every step undone the document is not the one it was'));
  for (const _ of live) assert.deepEqual(errorsIn(source.redo().problems), [], at('redo of the last undone'));
  assert.deepEqual(plain(doc()), plain(end), at('with every step redone the document is not the one it was'));
  return { refused, accepted, declined };
}

test('in any session, a word is there exactly when its step counts and no step that counts took it out', async () => {
  const seen = { refused: 0, accepted: 0, declined: 0 };
  const from = Number(process.env.JINSHU_HISTORY_FROM ?? 1);
  for (let seed = from; seed < from + SEEDS; seed++) {
    const had = await runSession(seed, FORMATS[seed % 2], seed % 4 > 1);
    for (const key of Object.keys(seen)) seen[key] += had[key];
  }
  assert.ok(seen.refused > 0, 'some steps wrote over the same words');
  assert.ok(seen.accepted > seen.declined, `${seen.accepted} suggestions were accepted, ${seen.declined} no longer fit`);
});

test('a paste keeps one copy of the neighbors and follows a move back and forth', async () => {
  const { worldOf, changesOf } = await import('./history.ts');
  const blocks = [line('A', 'a'), line('B', 'b'), line('C', 'c')];
  const rows = Array.from({ length: 500 }, (_, i) => line(String(i), 'r' + i));
  const beforeDoc = createDocument({ blocks });
  const afterDoc = createDocument({ blocks: [blocks[0], ...rows, ...blocks.slice(1)] });
  const changes = changesOf(worldOf(beforeDoc), { beforeDoc, afterDoc, ops: [] });
  assert.equal(changes.reduce((sum, change) => sum + (change.spot?.among.length ?? 0), 0), blocks.length);
  const { source, go, doc } = opened(blocks);
  const move = go(ANN, { op: 'move', id: 'c', to: { before: 'a' } });
  go(BEN, { op: 'insert', at: { after: 'a' }, blocks: rows });
  const pasted = doc();
  assert.equal(source.undo().status, 'applied');
  assert.deepEqual(doc().blocks, [blocks[2], blocks[0], blocks[1]]);
  assert.equal(source.redo().status, 'applied');
  assert.deepEqual(doc(), pasted);
  assert.equal(source.undo(move).status, 'applied');
  assert.deepEqual(doc(), afterDoc);
});

test('replacing one word in many fields segments the changed pair once', async t => {
  const { changesOf, worldOf } = await import('./history.ts');
  const lines = word => createDocument({ blocks: Array.from({ length: 100 }, (_, i) => line(`${word} here ${i}`, 'p' + i)) });
  const beforeDoc = lines('Words');
  const segment = t.mock.method(Intl.Segmenter.prototype, 'segment');
  const ops = beforeDoc.blocks.map(({ id }) => text(id, 0, 5, 'Notes'));
  changesOf(worldOf(beforeDoc), { beforeDoc, afterDoc: lines('Notes'), ops });
  assert.equal(segment.mock.callCount(), 2);
});
