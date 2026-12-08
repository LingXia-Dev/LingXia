import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import {
  applyOps,
  checkDocument,
  createDocument,
  loadDocument,
  normalizeDocument,
  paragraph,
  parseAgentMarkup,
  parseInlineMarkup,
  validateJsonSchema,
  validateSrc,
} from './index';

describe('schema and validation rules', () => {
  it('a protocol-relative src names no scheme, so allowedSrcSchemes refuses it', () => {
    const https = { allowedSrcSchemes: ['https'] };
    assert.equal(validateSrc('https://cdn.example/x.png', https), null);
    assert.match(validateSrc('//evil.example/x.png', https), /protocol-relative/);
    assert.match(validateSrc('\\\\evil.example/x.png', https), /protocol-relative/);
    assert.equal(validateSrc('images/x.png', https), null);
  });

  it('a schema-valued additionalProperties checks the extra keys; inherited names are not properties', () => {
    const schema = { type: 'object', properties: { label: { type: 'string' } }, additionalProperties: { type: 'number' } };
    assert.deepEqual(validateJsonSchema({ label: 'a', width: 3 }, schema), []);
    assert.equal(validateJsonSchema({ label: 'a', width: 'wide' }, schema).length, 1);
    const needs = { type: 'object', required: ['toString', 'constructor'] };
    assert.equal(validateJsonSchema({}, needs).length, 2);
    const closed = { type: 'object', additionalProperties: false };
    assert.equal(validateJsonSchema({ any: 1 }, closed).length, 1);
  });

  it('an lx: link is kept when allowedLxApps names its app, and dropped otherwise', () => {
    const markup = '<p>See <a href="lx://notes/today">today</a>.</p>';
    const allowed = parseAgentMarkup(markup, { check: { allowedLxApps: ['notes'] } });
    assert.equal(allowed.blocks[0].runs.find(run => run.link)?.link, 'lx://notes/today');
    const refused = parseAgentMarkup(markup);
    assert.equal(refused.blocks[0].runs.some(run => run.link), false);
    const inline = parseInlineMarkup('<a href="lx://notes/today">today</a>', { check: { allowedLxApps: ['notes'] } });
    assert.equal(inline.runs[0].link, 'lx://notes/today');
  });
});

describe('ids that do not fit the pattern, and old faults in untouched blocks', () => {
  it('loading re-mints a bad id and moves links to it', () => {
    const uuid = '3f2b8c1e-9a4d-4e6b-8c2f-1a2b3c4d5e6f';
    const doc = loadDocument({
      version: 1,
      blocks: [
        { id: 'Intro Part', type: 'paragraph', runs: [{ text: 'x' }] },
        { id: uuid, type: 'paragraph', runs: [{ text: 'y' }] },
        { id: 'p', type: 'paragraph', runs: [{ text: 'see', link: '#Intro Part' }, { text: ' and ' }, { text: 'that', link: `#${uuid}` }] },
      ],
    });
    const [a, b, p] = doc.blocks;
    assert.match(a.id, /^[a-z0-9][a-z0-9-]*$/);
    assert.match(b.id, /^[a-z0-9][a-z0-9-]*$/);
    assert.notEqual(a.id, b.id);
    assert.deepEqual(p.runs.map(r => r.link).filter(Boolean), [`#${a.id}`, `#${b.id}`]);
    assert.deepEqual(checkDocument(doc).filter(x => x.severity === 'error'), []);
  });

  it('an id that cannot be fitted gets the same new id on every load', () => {
    const raw = () => ({ version: 1, blocks: [{ id: '介绍', type: 'paragraph', runs: [{ text: 'x' }] }, { id: '', type: 'paragraph', runs: [{ text: 'y', link: '#介绍' }] }] });
    const [a, b] = [loadDocument(raw()), loadDocument(raw())];
    assert.deepEqual(a.blocks.map(x => x.id), b.blocks.map(x => x.id));
    assert.notEqual(a.blocks[0].id, a.blocks[1].id);
    assert.equal(a.blocks[1].runs[0].link, `#${a.blocks[0].id}`);
  });

  it('loading keeps the first holder of a repeated id and gives the later ones new ids, the same on every load', () => {
    const raw = () => ({
      version: 1,
      blocks: [
        { id: 'p1', type: 'paragraph', runs: [{ text: 'first' }] },
        { id: 'p1', type: 'paragraph', runs: [{ text: 'second', link: '#p1' }] },
        { id: 'l', type: 'list', style: 'bullet', items: [{ id: 'p1', runs: [{ text: 'item' }] }, { id: 'x', runs: [{ text: 'other' }] }] },
        { id: 'x', type: 'divider' },
      ],
    });
    const [a, b] = [loadDocument(raw()), loadDocument(raw())];
    const ids = d => [d.blocks[0].id, d.blocks[1].id, d.blocks[2].items[0].id, d.blocks[2].items[1].id, d.blocks[3].id];
    const got = ids(a);
    assert.deepEqual(ids(b), got, 'deterministic');
    assert.equal(got[0], 'p1', 'the first holder keeps it');
    assert.equal(got[3], 'x', 'a nested first holder keeps it too');
    assert.equal(new Set(got).size, got.length, 'no id repeats');
    for (const id of [got[1], got[2], got[4]]) assert.match(id, /^[a-z0-9_-]{1,32}$/);
    assert.equal(a.blocks[1].runs[0].link, '#p1', 'a link to the repeated id still points at its first holder');
    assert.deepEqual(checkDocument(a).filter(x => x.severity === 'error'), []);
    // An edit is still refused when it would make an id repeat.
    const dup = applyOps(a, [{ op: 'insert', at: { after: 'p1' }, blocks: [{ id: 'x', type: 'paragraph', runs: [{ text: 'again' }] }] }]);
    assert.ok(dup.problems.some(x => x.severity === 'error' && x.message.includes('Duplicate id')));
  });

  it('loading a normalized document re-mints on copies and leaves the caller\'s blocks as they were', () => {
    const shared = normalizeDocument({ version: 1, blocks: [paragraph('a', 'p1'), paragraph('b', 'p1')] });
    const loaded = loadDocument(shared);
    assert.notEqual(loaded.blocks[1].id, 'p1');
    assert.deepEqual(shared.blocks.map(b => b.id), ['p1', 'p1']);
  });

  it('an edit to one block is not refused for a fault the batch did not touch', () => {
    const doc = { version: 1, blocks: [{ id: 'Intro', type: 'paragraph', runs: [{ text: 'x' }] }, { id: 'p', type: 'paragraph', runs: [{ text: 'hello' }] }] };
    const res = applyOps(doc, [{ op: 'edit', id: 'p', find: 'hello', replace: 'bye' }]);
    assert.deepEqual(res.problems.filter(x => x.severity === 'error'), []);
    assert.equal(res.doc.blocks[1].runs[0].text, 'bye');
    const touched = applyOps(doc, [{ op: 'edit', id: 'Intro', find: 'x', replace: 'y' }]);
    assert.ok(touched.problems.some(x => x.severity === 'error'), 'a block the batch writes is still checked');
  });

  it('inline markup nested past the limit is refused, not a stack overflow', () => {
    const res = parseInlineMarkup('<b>'.repeat(10000) + 'x');
    assert.ok(res.problems.some(x => x.code === 'LIMIT'));
    assert.equal(parseInlineMarkup('<b><i>ok</i></b>').problems.length, 0);
  });
});

describe('op notes', () => {
  const doc = () => ({ version: 1, blocks: [{ id: 'p', type: 'paragraph', runs: [{ text: 'hello' }] }] });
  it('a noteWord names one of Jinshu note words; any other is refused before the op applies', () => {
    const named = applyOps(doc(), [{ op: 'delete', id: 'p', noteWord: { key: '@jinshu.note.delete' } }]);
    assert.ok(!named.problems.some(p => p.severity === 'error'), JSON.stringify(named.problems));
    const unknown = applyOps(doc(), [{ op: 'delete', id: 'p', noteWord: { key: '@jinshu.note.notAWord' } }]);
    assert.equal(unknown.doc.blocks.length, 1);
    assert.ok(unknown.problems.some(p => p.severity === 'error' && p.opIndex === 0 && p.message.includes('noteWord')), JSON.stringify(unknown.problems));
    const free = applyOps(doc(), [{ op: 'delete', id: 'p', note: 'any words at all' }]);
    assert.ok(!free.problems.some(p => p.severity === 'error'));
  });
});
