// The page's copy of a live document: a snapshot first, then only the blocks that changed.
import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import { applyOps, createDocument, heading, paragraph, plainText, table, tableRow } from '../schema/index.ts';
import { applyDocDelta, listDelta, patchList, patchSuggestions, receivedDocument } from './delta.ts';
import { topLevelBlockId } from '../internal/topOwners.ts';
import { applyBatch, createJinshuSource, serveOn, suggestionsOf } from '../testing/source.mjs';

const PERSON = { kind: 'person', id: 'editor' };
let batches = 0;
const edit = (source, ops) => applyBatch(source, { batchId: `b${++batches}`, origin: PERSON, base: source.getState().revision, mode: 'direct', ops });

const lastDelta = view => view.got.findLast(m => m.t === 'delta');

const bigDoc = n =>
  createDocument({
    title: 'Long',
    blocks: Array.from({ length: n }, (_, i) => (i % 10 === 0 ? heading(2, `Section ${i}`, { id: `h${i}` }) : paragraph(`Paragraph ${i} with **bold** and *italic* text.`, { id: `p${i}` }))),
  });

/** The id of the `n`th paragraph of `bigDoc`. */
const nth = n => `p${10 * Math.floor(n / 9) + (n % 9) + 1}`;

/** A page on a channel that copies each message as the bridge does, and patches its copy as the pages do. */
function page(source, role = 'editor') {
  const handlers = { data: new Set() };
  const view = { got: [], doc: null, revision: 0, resyncs: 0 };
  const channel = {
    send(msg) {
      msg = JSON.parse(JSON.stringify(msg));
      view.got.push(msg);
      if (msg.t === 'snapshot' || (msg.t === 'reject' && msg.snapshot)) {
        view.doc = msg.doc ?? msg.snapshot;
        view.revision = msg.revision;
      } else if (msg.t === 'delta') {
        if (msg.base !== view.revision) {
          view.resyncs += 1;
          [...handlers.data].forEach(fn => fn({ t: 'open', doc: 'd', role }));
          return;
        }
        view.doc = applyDocDelta(view.doc, msg);
        view.revision = msg.revision;
      }
    },
    onData(fn) {
      handlers.data.add(fn);
      return () => handlers.data.delete(fn);
    },
    closed: new Promise(() => {}),
    emit: msg => [...handlers.data].forEach(fn => fn(msg)),
  };
  serveOn(source, { doc: 'd', role }, channel);
  view.channel = channel;
  return view;
}

describe('live document: snapshot once, then deltas', () => {
  it('a returning page can replay positions across mixed batches and a rebased edit', () => {
    const doc = bigDoc(20);
    const source = createJinshuSource({ key: 'd', defaultDoc: doc });
    const view = page(source);
    const base = view.revision;
    const prefix = (blockId, text) => ({ op: 'text', target: { blockId }, from: 0, to: 0, insert: [{ text }] });
    edit(source, [prefix('p1', 'Paragraph '), { op: 'insert', at: { end: 'doc' }, blocks: [paragraph('Last')] }]);
    edit(source, [prefix('p2', 'Another ')]);
    view.channel.emit({ t: 'open', doc: 'd', role: 'editor', revision: base });
    const replay = view.got.findLast(m => m.t === 'snapshot').textOps;
    const again = applyOps(doc, replay).doc;
    assert.deepEqual(again.blocks.slice(1, 3), view.doc.blocks.slice(1, 3));

    const grid = table(['Name', 'Due'], [tableRow(['A', '0'], { id: 'row' })], { id: 't' });
    edit(source, [{ op: 'insert', at: { end: 'doc' }, blocks: [grid] }]);
    const at = view.revision;
    edit(source, [{ op: 'table-column', id: 't', action: 'insert', index: 0 }]);
    const before = view.doc;
    const op = { ...prefix('t', '1'), target: { blockId: 't', field: { cell: ['row', 1] } } };
    assert.equal(source.apply([op], { by: 'person', base: at }).status, 'applied');
    const message = view.got.findLast(m => m.t === 'delta' || m.t === 'snapshot');
    assert.deepEqual(applyOps(before, message.textOps).doc, view.doc);
  });

  it('an edit sends only its block, and the page keeps every other block as the same object', () => {
    const source = createJinshuSource({ key: 'd', defaultDoc: bigDoc(50) });
    const view = page(source);
    assert.equal(view.got[0].t, 'snapshot');
    const before = view.doc;
    edit(source, [{ op: 'edit', id: 'p5', find: 'Paragraph 5', replace: 'Changed' }]);
    const delta = lastDelta(view);
    assert.deepEqual(delta.blocks.map(b => b.id), ['p5']);
    assert.equal(delta.order, undefined, 'no order when nothing came, went or moved');
    assert.equal(delta.head, undefined);
    assert.deepEqual(view.doc, source.getState().doc);
    view.doc.blocks.forEach((b, i) => {
      if (b.id === 'p5') assert.notEqual(b, before.blocks[i]);
      else assert.equal(b, before.blocks[i], `${b.id} kept its identity`);
    });
  });

  it("the editor's normalized copy keeps unchanged blocks as the same objects too", () => {
    const source = createJinshuSource({ key: 'd', defaultDoc: bigDoc(30) });
    const view = page(source);
    const copy = receivedDocument(null, view.got[0]);
    edit(source, [{ op: 'edit', id: 'p7', find: 'Paragraph 7', replace: 'Seven' }]);
    const next = receivedDocument(copy, lastDelta(view));
    assert.deepEqual(next, source.getState().doc);
    next.blocks.forEach((b, i) => (b.id === 'p7' ? assert.notEqual(b, copy.blocks[i]) : assert.equal(b, copy.blocks[i], b.id)));
  });

  it('insert, move, delete and a new title patch to the same document as Logic holds', () => {
    const source = createJinshuSource({ key: 'd', defaultDoc: bigDoc(12) });
    const view = page(source, 'reader');
    edit(source, [{ op: 'insert', at: { after: 'p1' }, blocks: [paragraph('New one.', { id: 'n1' })] }]);
    // The new block, and at most the anchor the batch held while inserting.
    assert.deepEqual(lastDelta(view).blocks.map(b => b.id).filter(id => id !== 'p1'), ['n1']);
    edit(source, [{ op: 'move', id: 'p3', to: { before: 'h0' } }]);
    edit(source, [{ op: 'delete', id: 'p4' }]);
    edit(source, [{ op: 'set-meta', title: 'Renamed' }]);
    const deltas = view.got.filter(m => m.t === 'delta');
    assert.equal(deltas.length, 4);
    assert.ok(deltas.slice(0, 3).every(d => d.order), 'order goes with every insert, move and delete');
    assert.equal(deltas[3].head.title, 'Renamed');
    assert.deepEqual(deltas[3].blocks, []);
    assert.deepEqual(view.doc, source.getState().doc);
    assert.equal(view.got.filter(m => m.t === 'snapshot').length, 1);
  });

  it('a change to every block goes as a snapshot, and a refused batch still brings one', () => {
    const source = createJinshuSource({ key: 'd', defaultDoc: bigDoc(4) });
    const view = page(source);
    edit(source, source.getState().doc.blocks.map(b => ({ op: 'replace', id: b.id, blocks: [paragraph(`Again ${b.id}`, { id: b.id })] })));
    assert.equal(view.got.filter(m => m.t === 'delta').length, 0);
    assert.equal(view.got.filter(m => m.t === 'snapshot').length, 2);
    view.channel.emit({ t: 'ops', batch: { batchId: 'bad', origin: PERSON, base: source.getState().revision, mode: 'direct', ops: [{ op: 'edit', id: 'nope', find: 'a', replace: 'b' }] } });
    const reject = view.got.at(-1);
    assert.equal(reject.t, 'reject');
    assert.ok(reject.snapshot);
    edit(source, [{ op: 'edit', id: 'p1', find: 'Again', replace: 'Then' }]);
    assert.deepEqual(lastDelta(view).blocks.map(b => b.id), ['p1']);
    assert.deepEqual(view.doc, source.getState().doc);
  });

  it('a page whose copy does not match the delta asks again and gets a snapshot', () => {
    const source = createJinshuSource({ key: 'd', defaultDoc: bigDoc(6) });
    const view = page(source);
    view.revision = -1;
    edit(source, [{ op: 'edit', id: 'p1', find: 'Paragraph', replace: 'Para' }]);
    assert.equal(view.resyncs, 1);
    assert.equal(view.got.filter(m => m.t === 'snapshot').length, 2);
    assert.deepEqual(view.doc, source.getState().doc);
  });
});

describe('waiting suggestions and the history travel as changes', () => {
  const suggest = (source, id) => applyBatch(source, { batchId: `s-${id}`, origin: { kind: 'agent', id: 'a' }, base: source.getState().revision, mode: 'suggest', ops: [{ op: 'edit', id, find: 'Paragraph', replace: 'Text' }] });

  it('a page holds the lists Logic has, and the same object for each entry that did not change', () => {
    const source = createJinshuSource({ key: 'd', defaultDoc: bigDoc(60) });
    const view = page(source);
    let held = [];
    let steps = [];
    let at = 0;
    const check = what => {
      const before = held;
      for (const msg of view.got.slice(at)) {
        if (msg.t === 'suggestions') held = patchSuggestions(held, msg);
        if (msg.t === 'history') steps = patchList(steps, msg, entry => entry.batchId);
      }
      at = view.got.length;
      assert.deepEqual(held, suggestionsOf(source), what);
      return before.filter(entry => held.includes(entry)).length;
    };
    for (let i = 0; i < 12; i++) suggest(source, nth(i * 2));
    check('made');
    const ids = held.map(({ id }) => id);
    source.answerSuggestion(ids[3], 'accept');
    check('accepted');
    source.answerSuggestion(ids[7], 'reject');
    assert.ok(check('refused') >= 9);
    edit(source, [{ op: 'edit', id: nth(10), find: 'Paragraph', replace: 'Mine' }]);
    check('edited under one of them');
    source.undo();
    check('undone');
    const late = page(source);
    assert.deepEqual(patchSuggestions([], late.got.find(m => m.t === 'suggestions')), held);
    assert.deepEqual(late.got.find(m => m.t === 'history').changed, steps, 'the history of a page that was there all along');
  });

  it('one more suggestion, one answered and one edit cost the same among 400 as among 20', () => {
    const sizes = count => {
      const source = createJinshuSource({ key: 'd', defaultDoc: bigDoc(900) });
      const view = page(source);
      for (let i = 0; i < count; i++) suggest(source, nth(i));
      for (let i = 0; i < count / 2; i++) edit(source, [{ op: 'edit', id: nth(450 + i), find: 'Paragraph', replace: 'Text' }]);
      const sizeOf = fn => {
        const from = view.got.length;
        fn();
        return JSON.stringify(view.got.slice(from)).length;
      };
      return [
        sizeOf(() => suggest(source, nth(780))),
        sizeOf(() => source.answerSuggestion(suggestionsOf(source)[5].id, 'accept')),
        sizeOf(() => edit(source, [{ op: 'edit', id: nth(790), find: 'Paragraph', replace: 'Text' }])),
      ];
    };
    const [few, many] = [sizes(20), sizes(400)];
    for (const [i, what] of ['a suggestion made', 'one accepted', 'an edit'].entries()) assert.ok(many[i] < few[i] * 1.5 && many[i] < 8_000, `${what}: ${few[i]} bytes among 20, ${many[i]} among 400`);
  });

  it('a list that did more than lose, change and gain entries goes whole', () => {
    const [a, b, c] = ['a', 'b', 'c'].map(key => ({ key }));
    const between = (prev, next) => {
      const delta = listDelta(prev, next, ({ key }) => key);
      assert.deepEqual(patchList(prev, delta, ({ key }) => key), next);
      return delta;
    };
    assert.deepEqual(between([a, b], [a, c]), { changed: [c], gone: ['b'] });
    assert.deepEqual(between([a, b], [b, a]), { changed: [b, a], all: true });
    assert.deepEqual(between([a], []), { changed: [], gone: ['a'] });
    assert.equal(listDelta([a, b], [a, b], ({ key }) => key), null);
  });
});

describe('what an edit costs in a long document', () => {
  /** How many entries `fn` puts in maps and sets, and how often it reads what kind of block one of `doc` is. */
  const workOf = (doc, fn) => {
    let count = 0;
    for (const block of doc.blocks) {
      const { type } = block;
      Object.defineProperty(block, 'type', { enumerable: true, configurable: true, get: () => (count++, type) });
    }
    const [{ set }, { add }] = [Map.prototype, Set.prototype];
    Map.prototype.set = function (key, value) { count++; return set.call(this, key, value); };
    Set.prototype.add = function (value) { count++; return add.call(this, value); };
    try {
      fn();
    } finally {
      Map.prototype.set = set;
      Set.prototype.add = add;
    }
    return count;
  };
  const kinds = {
    'a key in a paragraph': [{ op: 'edit', id: 'p15', find: 'Paragraph', replace: 'Text' }],
    'Enter': [{ op: 'split', id: 'p15', at: 4, newId: 'n1' }],
    'Backspace': [{ op: 'merge', id: 'p15', into: 'p14' }],
    'a deleted block': [{ op: 'delete', id: 'p15' }],
    'a block moved two down': [{ op: 'move', id: 'p15', to: { after: 'p17' } }],
  };
  for (const [name, ops] of Object.entries(kinds)) {
    it(`${name}: neither the message nor the work grows with the document`, () => {
      const costs = count => {
        const source = createJinshuSource({ key: 'd', defaultDoc: bigDoc(count) });
        const view = page(source);
        const known = receivedDocument(null, view.got[0]);
        // As on a page someone is editing: every block was checked once, and what each holds is known.
        applyOps(known, [{ op: 'delete', id: 'p1' }]);
        for (const { id } of [...known.blocks.slice(0, 20), { id: 'nowhere' }]) topLevelBlockId(known, id);
        let local;
        const applied = workOf(known, () => (local = applyOps(known, ops)));
        assert.deepEqual(local.problems, []);
        edit(source, ops);
        const message = lastDelta(view);
        let next;
        const received = workOf(known, () => {
          next = receivedDocument(known, message);
          topLevelBlockId(next, 'p1');
          topLevelBlockId(next, 'nowhere');
        });
        assert.deepEqual(next, source.getState().doc);
        return { applied, received, bytes: JSON.stringify(message).length };
      };
      const [short, long] = [costs(300), costs(3000)];
      assert.ok(long.bytes < 700 && long.bytes - short.bytes < 16, `${short.bytes} and ${long.bytes} bytes`);
      assert.ok(long.applied - short.applied < 20, `to apply it ${short.applied}, ten times the blocks ${long.applied}`);
      assert.ok(long.received - short.received < 20, `to receive it ${short.received}, ten times the blocks ${long.received}`);
    });
  }

  /** What each block holds is read once and kept, so the work counted after this is an edit's own. */
  const readOnce = source => {
    for (const id of [nth(0), nth(0)]) edit(source, Array.from({ length: 40 }, (_, i) => ({ op: 'text', target: { blockId: id }, from: 0, to: 0, insert: [{ text: `${i}` }] })));
    topLevelBlockId(source.getState().doc, 'nowhere');
  };

  it('undoing a batch 150 steps back costs a little for each step, and next to nothing for the length of the document', () => {
    const cost = (count, steps) => {
      const source = createJinshuSource({ key: 'd', defaultDoc: bigDoc(count) });
      readOnce(source);
      const { batchId } = edit(source, [{ op: 'edit', id: nth(200), find: 'Paragraph', replace: 'Text' }]);
      for (let i = 0; i < steps; i++) edit(source, [{ op: 'edit', id: nth(i + 1), find: 'Paragraph', replace: 'Text' }]);
      const work = workOf(source.getState().doc, () => source.undo(batchId));
      assert.match(plainText(source.getState().doc.blocks.find(b => b.id === nth(200)).runs), /^Paragraph/);
      return work;
    };
    const [near, far, farInLong] = [cost(300, 10), cost(300, 150), cost(3000, 150)];
    assert.ok(far - near < 140 * 300, `${near} ten steps back, ${far} a hundred and fifty`);
    assert.ok(farInLong - far < 2_700 * 4, `${far} among 300 blocks, ${farInLong} among 3,000`);
  });

  it('words written and taken out again long ago cost an undo nothing', () => {
    const cost = rounds => {
      const source = createJinshuSource({ key: 'd', defaultDoc: bigDoc(20) });
      let last;
      const write = (from, to, text) => {
        last = `a${++batches}`;
        applyBatch(source, { batchId: last, origin: { kind: 'agent', id: 'helper' }, base: source.getState().revision, ops: [{ op: 'text', target: { blockId: 'p1' }, from, to, insert: text ? [{ text }] : [] }] });
      };
      for (let i = 0; i < rounds; i++) {
        write(0, 0, `${i} `);
        write(0, `${i} `.length);
        if (i % 50 === 0) for (const act of ['undo', 'redo']) assert.deepEqual(source[act](act === 'undo' ? last : undefined).problems, []);
      }
      // What it goes over: the length of each list it takes a part of.
      let went = 0;
      const { slice } = Array.prototype;
      Array.prototype.slice = function (...args) { went += this.length; return slice.apply(this, args); };
      try {
        source.undo(last);
      } finally {
        Array.prototype.slice = slice;
      }
      return went;
    };
    const [few, many] = [cost(150), cost(600)];
    assert.ok(many < few * 1.2, `${few} after 150 words, ${many} after 600`);
  });

  it('a batch of 200 ops through a source is one message, and goes over the document only a few times', () => {
    const cost = count => {
      const source = createJinshuSource({ key: 'd', defaultDoc: bigDoc(count) });
      const view = page(source);
      readOnce(source);
      const from = view.got.length;
      const work = workOf(source.getState().doc, () => edit(source, Array.from({ length: 200 }, (_, i) => ({ op: 'edit', id: nth(i + 1), find: 'Paragraph', replace: 'Text' }))));
      const got = view.got.slice(from);
      assert.equal(got.filter(m => m.t === 'delta').length, 1);
      return { work, bytes: JSON.stringify(got).length };
    };
    const [short, long] = [cost(300), cost(3000)];
    assert.ok(long.bytes - short.bytes < 1_000, `${short.bytes} and ${long.bytes} bytes`);
    assert.ok(long.work - short.work < 2_700 * 6, `${short.work} and ${long.work}`);
  });
});
