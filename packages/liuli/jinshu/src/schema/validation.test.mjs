import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { runInNewContext } from 'node:vm';

import {
  applyOps,
  checkDocument,
  createDocument,
  loadDocument,
  normalizeDocument,
  paragraph,
  markupToBlocks,
  parseInlineMarkup,
  validateJsonSchema,
  validateSrc,
} from './internal';

describe('schema and validation rules', () => {
  it('a protocol-relative src names no scheme, so allowedSrcSchemes refuses it', () => {
    const https = { allowedSrcSchemes: ['https'] };
    assert.equal(validateSrc('https://cdn.example/x.png', https), null);
    assert.match(validateSrc('//evil.example/x.png', https), /protocol-relative/);
    assert.match(validateSrc('\\\\evil.example/x.png', https), /protocol-relative/);
    assert.equal(validateSrc('images/x.png', https), null);
  });

  it('a relative src stays under its root, however the way out is written, and a hidden scheme is one', () => {
    const cases = {
      'images/../x.png': true, 'a..b/x.png': true, 'x.png?from=../../y': true, 'x.png#../..': true, '50%25.png': true,
      '../x.png': false, '..\\x.png': false, '%2e%2e/x.png': false, '%2E./x.png': false, 'a/..%2f..%2fx.png': false, 'a\\..\\..\\x.png': false, 'a%5c..%5c..%5cx.png': false, '.\t./x.png': false, '/../x.png': false,
      'java\nscript:alert(1)': false, '\u0001javascript:alert(1)': false,
    };
    assert.deepEqual(Object.fromEntries(Object.keys(cases).map(src => [src, validateSrc(src) === null])), cases);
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
    const allowed = markupToBlocks(markup, { allowedLxApps: ['notes'] });
    assert.equal(allowed.blocks[0].runs.find(run => run.link)?.link, 'lx://notes/today');
    const refused = markupToBlocks(markup);
    assert.equal(refused.blocks[0].runs.some(run => run.link), false);
    const inline = parseInlineMarkup('<a href="lx://notes/today">today</a>', { check: { allowedLxApps: ['notes'] } });
    assert.equal(inline.runs[0].link, 'lx://notes/today');
  });
});

describe('one meaning, one canonical form', () => {
  const doc = blocks => ({ version: 1, blocks });
  const only = block => normalizeDocument(doc([block])).blocks[0];
  const errors = d => checkDocument(d).filter(p => p.severity === 'error').map(p => p.message);
  const video = extra => ({ id: 'v', type: 'video', src: 'https://e.example/a.mp4', ...extra });

  it('checked lives only in a task list and start only in an ordered one', () => {
    const item = { id: 'i', checked: true, runs: [{ text: 'x' }] };
    assert.deepEqual(only({ id: 'l', type: 'list', style: 'bullet', start: 4, items: [item] }).items[0], { id: 'i', runs: [{ text: 'x' }] });
    assert.equal(only({ id: 'l', type: 'list', style: 'bullet', start: 4, items: [item] }).start, undefined);
    assert.equal(only({ id: 'l', type: 'list', style: 'task', items: [item] }).items[0].checked, true);
    assert.equal(only({ id: 'l', type: 'list', style: 'ordered', start: 4, items: [item] }).start, 4);
  });

  it('highlighted lines and chapters are written in order, lines once each', () => {
    assert.deepEqual(only({ id: 'k', type: 'code', language: 'js', code: 'a\nb\nc', highlightLines: [3, 1, 3] }).highlightLines, [1, 3]);
    const chapters = only(video({ chapters: [{ atMs: 5000, title: 'b' }, { atMs: 0, title: 'a' }] })).chapters;
    assert.deepEqual(chapters.map(c => c.title), ['a', 'b']);
  });

  it('a language tag is checked and stored in its canonical case', () => {
    assert.equal(normalizeDocument({ version: 1, lang: 'zh-cn', blocks: [paragraph('x')] }).lang, 'zh-CN');
    assert.match(errors({ version: 1, lang: 'not a tag', blocks: [paragraph('x')] })[0], /BCP 47/);
  });

  it('a video cannot say seek "any": its own rule only tightens the app\'s', () => {
    assert.match(errors(doc([video({ seek: 'any' })]))[0], /seek/);
    assert.deepEqual(errors(doc([video({ seek: 'played-only' })])), []);
  });

  it('two chapters cannot start together, and a chapter past the duration is a warning', () => {
    assert.match(errors(doc([video({ chapters: [{ atMs: 0, title: 'a' }, { atMs: 0, title: 'b' }] })]))[0], /same atMs/);
    const late = checkDocument(doc([video({ durationMs: 1000, chapters: [{ atMs: 2000, title: 'a' }] })]));
    assert.deepEqual(late.map(p => p.severity), ['warning']);
  });

  it('two subtitles a person could not tell apart are refused', () => {
    const track = { lang: 'en', label: 'English', vtt: 'WEBVTT' };
    assert.match(errors(doc([video({ subtitles: [track, { ...track, lang: 'EN' }] })]))[0], /could not tell them apart/);
    assert.deepEqual(errors(doc([video({ subtitles: [track, { ...track, label: 'English (SDH)' }] })])), []);
  });

  it('an image gives width and height together or neither', () => {
    const image = extra => doc([{ id: 'i', type: 'image', src: 'https://e.example/a.png', alt: '', ...extra }]);
    assert.match(errors(image({ width: 300 }))[0], /width and height go together/);
    assert.deepEqual(errors(image({ width: 300, height: 200 })), []);
  });

  it('meta that JSON cannot carry is named, not a crash; a plain object from another realm is JSON', () => {
    assert.deepEqual(errors({ version: 1, meta: { a: { b: 1n } }, blocks: [paragraph('x')] }), ['document: meta.a.b is not a JSON value.']);
    assert.deepEqual(errors({ version: 1, meta: { at: new Date(0) }, blocks: [paragraph('x')] }), ['document: meta.at is not a JSON value.']);
    assert.deepEqual(errors({ version: 1, meta: runInNewContext('({ a: { b: [1] } })'), blocks: [paragraph('x')] }), []);
  });

  it('a table cell is an object holding its runs', () => {
    const tableOf = cells => doc([{ id: 't', type: 'table', rows: [{ id: 'r', cells }] }]);
    assert.deepEqual(errors(tableOf([{ runs: [{ text: 'a' }] }])), []);
    assert.match(errors(tableOf([[{ text: 'a' }]]))[0], /a cell must be an object \{ runs \}/);
    assert.match(errors(tableOf([{ runs: [], span: 2 }]))[0], /Unknown field "span" on table cell/);
    assert.deepEqual(only({ id: 't', type: 'table', rows: [{ id: 'r', cells: [{ runs: [{ text: 'a' }, { text: 'b' }] }] }] }).rows[0].cells, [{ runs: [{ text: 'ab' }] }]);
  });

  it('a bare markup flag reads as true', () => {
    const { blocks, problems } = markupToBlocks('<details id="d" defaultOpen><summary>s</summary><p id="p">x</p></details>');
    assert.deepEqual(problems, []);
    assert.equal(blocks[0].defaultOpen, true);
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
        // The document's own name in a place such as { end: 'doc' }.
        { id: 'doc', type: 'paragraph', runs: [{ text: 'z' }] },
        { id: 'p', type: 'paragraph', runs: [{ text: 'see', link: '#Intro Part' }, { text: ' and ' }, { text: 'that', link: `#${uuid}` }] },
      ],
    });
    const [a, b, named, p] = doc.blocks;
    assert.notEqual(named.id, 'doc');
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
    const shared = normalizeDocument({ version: 1, blocks: [paragraph('a', { id: 'p1' }), paragraph('b', { id: 'p1' })] });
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

  it('blocks nest 16 deep, lists and columns counted with the rest; the first one deeper is named, once', () => {
    const nested = (depth, lists = 0) => {
      let block = { id: 'words', type: 'paragraph', runs: [{ text: 'x' }] };
      for (let i = depth; i > 0; i--) {
        const id = `n${i}`;
        block = depth - i < lists ? { id, type: 'list', style: 'bullet', items: [{ id: `${id}i`, runs: [], blocks: [block] }] }
          : i === 1 ? { id, type: 'columns', columns: [{ id: 'c1', blocks: [block] }, { id: 'c2', blocks: [{ id: 'q', type: 'paragraph', runs: [] }] }] }
          : { id, type: i % 2 ? 'quote' : 'callout', ...(i % 2 ? {} : { tone: 'info' }), blocks: [block] };
      }
      return { version: 1, blocks: [block] };
    };
    const errors = doc => checkDocument(normalizeDocument(doc)).filter(p => p.severity === 'error').map(p => [p.code, p.id]);
    assert.deepEqual([errors(nested(16)), errors(nested(16, 6))], [[], []]);
    assert.deepEqual(errors(nested(17)), [['LIMIT', 'n17']]);
    assert.deepEqual(errors(nested(40)), [['LIMIT', 'n17']]);
    assert.ok(errors(nested(19, 6)).every(([code]) => code === 'LIMIT'));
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
  });
});

it('checks text, mark and split offsets against the field after each edit and rolls back the batch', () => {
  const doc = normalizeDocument({ version: 1, blocks: [paragraph('abc', { id: 'p' })] });
  const target = { blockId: 'p' };
  const shrink = { op: 'text', target, from: 1, to: 3, insert: [] };
  for (const stale of [
    { op: 'text', target, from: 2, to: 2, insert: [{ text: 'x' }] },
    { op: 'mark', target, from: 0, to: 2, add: { bold: true } },
    { op: 'split', id: 'p', at: 2, newId: 'q' },
  ]) {
    const result = applyOps(doc, [shrink, stale]);
    assert.deepEqual(result.doc, doc);
    assert.equal(result.problems[0].opIndex, 1);
    assert.match(result.problems[0].message, /p\.runs.*0\.\.1/);
  }
  assert.deepEqual(applyOps(doc, [shrink, { op: 'split', id: 'p', at: 1, newId: 'q' }]).problems, []);
});
