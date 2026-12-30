import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import { createDocument, diffDocuments, exportAiSchema, paragraph, wordChanges } from './internal.ts';
import { matchedIds } from './diff.ts';

const doc = (...pairs) => createDocument({ blocks: pairs.map(([id, text]) => paragraph(text, { id })) });

describe('diffDocuments moves', () => {
  it('one block moving up is the only move', () => {
    const a = doc(['a', 'A'], ['b', 'B'], ['c', 'C'], ['d', 'D']);
    const b = doc(['d', 'D'], ['a', 'A'], ['b', 'B'], ['c', 'C']);
    const diff = diffDocuments(a, b);
    assert.equal(diff.stats.moved, 1);
    assert.deepEqual(diff.entries.filter(e => e.kind === 'moved').map(e => e.id), ['d']);
    assert.equal(diff.stats.unchanged, 3);
  });

  it('a block both moved and edited reports both', () => {
    const a = doc(['a', 'A'], ['b', 'B'], ['c', 'C']);
    const b = doc(['c', 'C edited'], ['a', 'A'], ['b', 'B']);
    const diff = diffDocuments(a, b);
    const c = diff.entries.find(e => e.id === 'c');
    assert.equal(c.kind, 'modified');
    assert.deepEqual(c.moved, { fromIndex: 2, toIndex: 0 });
    assert.equal(diff.stats.moved, 0, 'one entry, counted once');
    assert.equal(diff.stats.modified, 1);
  });
});

describe('diffDocuments in place of others', () => {
  it('lists what went before what came in its place', () => {
    const kinds = diff => diff.entries.map(e => `${e.kind} ${e.id}`);
    assert.deepEqual(kinds(diffDocuments(doc(['a', 'A'], ['b', 'B'], ['c', 'C'], ['d', 'D']), doc(['a', 'A'], ['x', 'X'], ['y', 'Y'], ['d', 'D']))),
      ['unchanged a', 'removed b', 'removed c', 'added x', 'added y', 'unchanged d']);
    assert.deepEqual(kinds(diffDocuments(doc(['a', 'A'], ['b', 'B']), doc(['x', 'X'], ['a', 'A']))), ['added x', 'unchanged a', 'removed b']);
  });
});

describe('matchedIds', () => {
  it('a list written again keeps the ids of as many items as stayed, in their order', () => {
    // Each letter is an item's words; the ids are its place before, and `+` where it is new.
    const matched = (was, now) => matchedIds([...was].map((text, i) => ({ id: `${i}`, text })), [...now].map((text, i) => ({ id: `new${i}`, text }))).map(item => (item.id.startsWith('new') ? '+' : item.id)).join('');
    for (const [was, now, ids] of [
      ['abc', 'xabc', '+012'],
      ['abc', 'ac', '02'],
      ['abcd', 'axcd', '0123'],
      ['aaa', 'baa', '012'],
      ['aaba', 'bac', '23+'],
    ]) assert.equal(matched(was, now), ids, `${was} → ${now}`);
  });
});

describe('diffDocuments beyond the blocks', () => {
  const doc = (title, frontMatter) => createDocument({ blocks: [paragraph('Same', { id: 'a' })], ...(title === undefined ? {} : { title }), ...(frontMatter ? { meta: { frontMatter } } : {}) });

  it('a changed title is a change of its own, counted by what happened to it', () => {
    const changed = diffDocuments(doc('Old title'), doc('New title'));
    assert.deepEqual(changed.title, { before: 'Old title', after: 'New title' });
    assert.equal(changed.stats.modified, 1);
    assert.deepEqual([diffDocuments(doc(), doc('Named')).title, diffDocuments(doc(), doc('Named')).stats.added], [{ before: '', after: 'Named' }, 1]);
    assert.equal(diffDocuments(doc('Named'), doc('')).stats.removed, 1);
    assert.ok(!('title' in diffDocuments(doc('Same'), doc('Same'))) && !('title' in diffDocuments(doc(), doc(''))));
  });

  it("so is a Markdown file's front matter", () => {
    const { frontMatter, stats } = diffDocuments(doc('T', 'tags: a'), doc('T', 'tags: b'));
    assert.deepEqual([frontMatter, stats.modified], [{ before: 'tags: a', after: 'tags: b' }, 1]);
  });
});

describe('diffDocuments on a long document', () => {
  it('reads only the blocks an edit reached, and compares no words until asked', () => {
    let read = 0;
    const watched = text => ({ id: `p-${text}`, type: 'paragraph', runs: [{ text }], toJSON() { read += 1; return { ...this, toJSON: undefined }; } });
    const blocks = Array.from({ length: 5000 }, (_, i) => watched(`Paragraph ${i} of a long document`));
    const edited = { ...watched('Paragraph 9 of a long document'), runs: [{ text: 'Paragraph 9 of a longer document' }] };
    const diff = diffDocuments({ version: 1, blocks }, { version: 1, blocks: blocks.with(9, edited) });
    assert.deepEqual([diff.stats.modified, diff.stats.unchanged, read], [1, 4999, 2]);
    let segmented = 0;
    const words = wordChanges(diff.entries[9], { segmenter: text => (segmented++, text.split(/(?= )/)) });
    assert.deepEqual([words.filter(w => w.kind !== 'equal'), segmented], [[{ kind: 'delete', text: ' long' }, { kind: 'insert', text: ' longer' }], 2]);
  });

  it('shows a block whole where its words say little: rewritten text, marks only, or no text', () => {
    const changed = (before, after) => diffDocuments({ version: 1, blocks: [before] }, { version: 1, blocks: [after] }).entries[0];
    const p = (text, marks = {}) => ({ id: 'p', type: 'paragraph', runs: [{ text, ...marks }] });
    const rewritten = changed(p('One two three'), p('Something else entirely here'));
    assert.equal(wordChanges(rewritten), null);
    assert.ok(wordChanges(rewritten, { mode: 'inline' }).length > 0);
    assert.equal(wordChanges(changed(p('One two'), p('One two three')), { mode: 'block' }), null);
    const marks = changed(p('One'), p('One', { bold: true }));
    assert.deepEqual([marks.marksOnly, wordChanges(marks, { mode: 'inline' })], [true, null]);
    assert.equal(wordChanges(changed({ id: 'd', type: 'image', src: 'a.png' }, { id: 'd', type: 'image', src: 'b.png' })), null);
  });
});

describe('jinshu_edit update attributes schema', () => {
  const attributes = () => {
    const update = exportAiSchema().operationsSchema.items.oneOf.find(s => s.properties?.op?.const === 'update');
    return update.properties.attributes.properties;
  };
  const accepts = (schema, kind) => (schema.anyOf ?? [schema]).some(s => (kind === 'null' ? s.type === 'null' : s.type === kind));

  it('a field name several block types share takes each of their types', () => {
    const title = attributes().title;
    assert.ok(accepts(title, 'string'), 'audio title is a string');
    assert.ok(accepts(title, 'array'), 'callout title is inlines');
  });

  it('an optional field accepts null, which removes it', () => {
    const { caption, alt } = attributes();
    assert.ok(accepts(caption, 'null'));
    assert.ok(accepts(alt, 'null'));
  });
});

describe('applyOps returns its ops with the ids it minted', () => {
  it('applying them again gives the same document', async () => {
    const { applyOps, table } = await import('./index.ts');
    const base = createDocument({ title: 'T', blocks: [paragraph('One', { id: 'p1' }), table(null, [['a']], { id: 't' })] });
    const cases = [
      [{ op: 'insert', at: { end: 'doc' }, markup: '<p>New</p><list><li>x</li></list>' }],
      [{ op: 'replace', id: 'p1', blocks: [{ type: 'paragraph', runs: [{ text: 'A' }] }, { type: 'quote', blocks: [{ type: 'paragraph', runs: [] }] }] }],
      [{ op: 'table-row', id: 't', action: 'insert' }],
      [{ op: 'set-type', id: 'p1', type: 'callout' }],
      [{ op: 'rewrite', markup: '<doc title="New"><p>One</p><p>Fresh</p></doc>' }],
    ];
    for (const ops of cases) {
      const first = applyOps(base, ops);
      assert.deepEqual(first.problems.filter(p => p.severity === 'error'), [], JSON.stringify(ops));
      assert.deepEqual(applyOps(base, first.ops).doc, first.doc, JSON.stringify(ops));
    }
  });
});
