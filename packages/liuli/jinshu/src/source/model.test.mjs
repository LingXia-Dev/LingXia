import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import { createDocument, heading, inlineMath, paragraph, plainText, quote } from '../schema/index.ts';
import { createJinshuSources } from './index.ts';
import { anySignal } from './signal.ts';
import { agentAs, applyBatch, createJinshuSource, serveOn, suggestionsOf } from '../testing/source.mjs';

const PERSON = { kind: 'person', id: 'editor' };
const AGENT = { kind: 'agent', id: 'helper' };
const wait = ms => new Promise(resolve => setTimeout(resolve, ms));
const lesson = () => createDocument({ title: 'W', blocks: [heading(1, 'W', { id: 'h' }), paragraph('First.', { id: 'p1' }), quote([paragraph('Inner.', { id: 'q1' })], { id: 'q' })] });

describe('the source model', () => {
  it('a range suggestion past math counts it as one place, and keeps the replacement\'s marks', () => {
    const doc = createDocument({ blocks: [{ ...paragraph('', { id: 'p' }), runs: [{ text: 'Area ' }, inlineMath('x^2'), { text: ' is small.' }] }] });
    const source = createJinshuSource({ key: 'r', defaultDoc: doc });
    const res = applyBatch(source, { batchId: 'b', origin: AGENT, base: source.getState().revision, mode: 'suggest', ops: [{ op: 'edit', id: 'p', find: 'small', replace: '<b>large</b>' }] });
    const sug = suggestionsOf(source).find(s => s.id === res.suggestionId);
    const [op] = sug.changes[0].ops;
    assert.deepEqual([op.op, op.from, op.to], ['text', 10, 15]);
    source.answerSuggestion(res.suggestionId, 'accept');
    const runs = source.getState().doc.blocks[0].runs;
    assert.equal(runs[1].math, 'x^2');
    assert.ok(runs.some(run => run.text === 'large' && run.bold), JSON.stringify(runs));
  });

  it('saves that overlap run one after another, each against the version the last returned', async () => {
    const bases = [];
    let open = 0;
    let most = 0;
    const source = createJinshuSource({
      key: 's',
      defaultDoc: lesson(),
      save: async ({ baseVersion: base }) => {
        open += 1;
        most = Math.max(most, open);
        bases.push(base);
        await wait(5);
        open -= 1;
        return { status: 'saved', version: `v${bases.length}` };
      },
    });
    applyBatch(source, { batchId: 'a', origin: PERSON, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'One' }] });
    const first = source.save();
    await wait(1);
    applyBatch(source, { batchId: 'b', origin: PERSON, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find: 'One', replace: 'Two' }] });
    await Promise.all([first, source.save()]);
    assert.equal(most, 1);
    assert.deepEqual(bases.slice(1), ['v1']);
  });

  it('forAgent({ since }) shows a top-level block when something inside it changed', () => {
    const source = createJinshuSource({ key: 'f', defaultDoc: lesson() });
    const since = source.getState().revision;
    applyBatch(source, { batchId: 'n', origin: PERSON, base: since, ops: [{ op: 'edit', id: 'q1', find: 'Inner', replace: 'Nested' }] });
    assert.match(agentAs(source, { kind: 'agent', id: 'reader' }).read({ since }).markup, /Nested/);
  });

  it('accepting an insert marks the new block, clears redo, and goes through validateBatch', () => {
    const seen = [];
    const source = createJinshuSource({ key: 'a', defaultDoc: lesson(), validateBatch: (_next, _prev, ctx) => (seen.push([ctx.origin.kind, ctx.suggestedBy?.id]), []) });
    applyBatch(source, { batchId: 'e', origin: PERSON, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'One' }] });
    source.undo();
    assert.equal(source.getState().canRedo, true);
    const res = applyBatch(source, { batchId: 'i', origin: AGENT, base: source.getState().revision, mode: 'suggest', ops: [{ op: 'insert', at: { after: 'p1' }, blocks: [paragraph('Added.', { id: 'p9' })] }] });
    seen.length = 0;
    source.answerSuggestion(res.suggestionId, 'accept');
    assert.deepEqual(seen, [['person', 'helper']], 'the app sees who accepts it and whose it is');
    assert.equal(source.getState().canRedo, false);
    assert.equal(agentAs(source, { kind: 'agent', id: 'reader' }).read({ since: source.getState().revision - 1 }).markup.includes('Added.'), true);
    assert.equal(agentAs(source, { kind: 'agent', id: 'reader' }).read({ since: source.getState().revision - 1 }).markup.includes('First.'), false, 'the anchor is not what changed');
  });

  it('an upload that returns extra fields still replaces the temporary path', async () => {
    const source = createJinshuSource({
      key: 'm',
      defaultDoc: lesson(),
      media: {
        pick: async () => ({ file: { path: 'lx://temp/a.png', name: 'a.png', size: 10, type: 'image/png' } }),
        upload: async () => ({ src: 'https://cdn.example/a.png', etag: 'abc', url: 'https://cdn.example/a.png' }),
      },
    });
    const sent = [];
    const handlers = new Set();
    serveOn(source, { role: 'editor' }, { send: msg => sent.push(msg), onData: fn => (handlers.add(fn), () => handlers.delete(fn)), closed: new Promise(() => {}) });
    [...handlers].forEach(fn => fn({ t: 'media', action: 'pick', kind: 'image', at: { after: 'p1' } }));
    await wait(10);
    const image = source.getState().doc.blocks.find(block => block.type === 'image');
    assert.equal(image.src, 'https://cdn.example/a.png');
  });

  it('pasted or dropped files become media blocks in order, each kind by its type', async () => {
    const uploaded = [];
    const source = createJinshuSource({
      key: 'f',
      defaultDoc: lesson(),
      media: {
        pick: async () => null,
        upload: async file => (uploaded.push(file.path), { src: `https://cdn.example/${file.name}` }),
      },
    });
    const handlers = new Set();
    serveOn(source, { role: 'editor' }, { send: () => {}, onData: fn => (handlers.add(fn), () => handlers.delete(fn)), closed: new Promise(() => {}) });
    const files = [
      { path: 'lx://temp/aa', type: 'image/png', name: 'shot.png', size: 10 },
      { path: 'lx://temp/bb', type: 'application/pdf', name: 'notes.pdf', size: 20 },
    ];
    [...handlers].forEach(fn => fn({ t: 'media', action: 'files', files, at: { after: 'p1' } }));
    await wait(10);
    const blocks = source.getState().doc.blocks;
    const at = blocks.findIndex(block => block.id === 'p1');
    assert.deepEqual(blocks.slice(at + 1, at + 3).map(block => block.type), ['image', 'file']);
    assert.equal(blocks[at + 1].src, 'https://cdn.example/shot.png');
    assert.deepEqual(uploaded, ['lx://temp/aa', 'lx://temp/bb']);
  });

  it('a failed open is tried again on the next open', async () => {
    let loads = 0;
    const sources = createJinshuSources(key => ({ load: async () => { loads += 1; if (loads === 1) throw Error('offline'); return { doc: lesson(), version: 'v1' }; } }));
    await assert.rejects(sources.open('k'));
    assert.ok(await sources.open('k'));
    assert.equal(loads, 2);
  });

  it('a combined signal stops listening to a long-lived one once nothing waits on it, or once another has ended the wait', () => {
    const listeners = new Set();
    const long = { aborted: false, addEventListener: (_t, fn) => listeners.add(fn), removeEventListener: (_t, fn) => listeners.delete(fn) };
    const short = new AbortController();
    let ended = 0;
    anySignal(long, short.signal).addEventListener('abort', () => { ended += 1; });
    short.abort();
    assert.deepEqual([ended, listeners.size], [1, 0]);
    for (let i = 0; i < 3; i += 1) {
      const both = anySignal(long);
      const done = () => {};
      both.addEventListener('abort', done);
      both.removeEventListener('abort', done);
    }
    assert.equal(listeners.size, 0);
  });

  it('a second stream is refused through its problems, not thrown', () => {
    const source = createJinshuSource({ key: 't', defaultDoc: lesson() });
    const writer = agentAs(source, AGENT);
    writer.read();
    writer.stream({ at: { end: 'doc' }, mode: 'direct' });
    const second = agentAs(source, AGENT).stream({ at: { end: 'doc' }, mode: 'direct' });
    assert.equal(second.push('<p>x</p>').problems[0].code, 'REJECTED');
    assert.equal(second.finish().problems[0].code, 'REJECTED');
    assert.equal(plainText(source.getState().doc.blocks[1].runs), 'First.');
  });
});

describe('an edit in a long document', () => {
  const PERSON = { kind: 'person', id: 'editor' };
  const COUNT = 2000;
  /** A source whose blocks count how often their text is read once it is open and edited once. */
  const watched = () => {
    const source = createJinshuSource({ key: 'long', defaultDoc: createDocument({ blocks: Array.from({ length: COUNT }, (_, i) => paragraph(`Paragraph ${i}`, { id: `p${i}` })) }) });
    const edit = (ops, batchId = `b${Math.random()}`) => applyBatch(source, { batchId, origin: PERSON, base: source.getState().revision, ops });
    const type = i => ({ op: 'replace', id: `p${i}`, blocks: [{ type: 'paragraph', runs: [{ text: `typed ${Math.random()}` }, { inline: 'x-app-chip', id: `chip${i}`, version: 1, attributes: {}, fallback: 'chip' }] }] });
    edit([type(0)], 'first');
    let reads = 0;
    for (const block of source.getState().doc.blocks.slice(200)) {
      const { runs } = block;
      Object.defineProperty(block, 'runs', { enumerable: true, get: () => (reads++, runs) });
    }
    const readsOf = fn => {
      reads = 0;
      fn();
      return reads;
    };
    return { source, edit, type, readsOf };
  };

  it('one edit reads no block it does not change, and a hundred at once no more', () => {
    const { edit, type, readsOf } = watched();
    assert.equal(readsOf(() => assert.deepEqual(edit([type(1)]).problems, [])), 0);
    const many = Array.from({ length: 100 }, (_, i) => type(i + 2));
    assert.ok(readsOf(() => assert.deepEqual(edit(many).problems, [])) <= COUNT, 'each at most once, for all hundred');
  });

  it('undoing an old batch does not read the document again for each batch since', () => {
    const { source, edit, type, readsOf } = watched();
    for (let i = 1; i < 120; i++) edit([type(i)]);
    assert.ok(readsOf(() => assert.deepEqual(source.undo('first').problems, [])) <= COUNT);
    assert.equal(source.getState().doc.blocks[0].runs[0].text, 'Paragraph 0');
    assert.match(source.getState().doc.blocks[119].runs[0].text, /typed/);
  });
});

it('stream results keep the open line and completed blocks from that push', () => {
  const source = createJinshuSource({ key: 'a', defaultDoc: lesson() });
  const writer = agentAs(source, AGENT);
  writer.read();
  const stream = writer.stream({ at: { end: 'doc' } });
  const first = stream.push('<p>A</p><p>B');
  const second = stream.push('C</p><p>D</p>');
  stream.finish();
  assert.deepEqual(first.blocks.map(b => plainText(b.runs)), ['A', 'B']);
  assert.equal(first.blocks, first.blocks);
  assert.deepEqual(second.blocks.map(b => plainText(b.runs)), ['A', 'BC', 'D']);
});
