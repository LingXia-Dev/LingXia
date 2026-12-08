// The page's copy of a live document: a snapshot first, then only the blocks that changed.
import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import { applyOps, createDocument, heading, paragraph, plainText } from '../schema/index.ts';
import { createJinshuSource } from './index.ts';
import { applyDocDelta, receivedDocument } from './delta.ts';

const HUMAN = { kind: 'human', id: 'editor' };
let batches = 0;
const edit = (source, ops) => source.apply({ batchId: `b${++batches}`, origin: HUMAN, base: source.getState().revision, mode: 'direct', ops });

const lastDelta = view => view.got.findLast(m => m.t === 'delta');

const bigDoc = n =>
  createDocument({
    title: 'Long',
    blocks: Array.from({ length: n }, (_, i) => (i % 10 === 0 ? heading(2, `Section ${i}`, `h${i}`) : paragraph(`Paragraph ${i} with **bold** and *italic* text.`, `p${i}`))),
  });

/** A page on a channel that copies each message as the bridge does, and patches its copy as the pages do. */
function page(source, role = 'editor') {
  const handlers = { data: new Set(), close: new Set() };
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
    onClose(fn) {
      handlers.close.add(fn);
      return () => handlers.close.delete(fn);
    },
    emit: msg => [...handlers.data].forEach(fn => fn(msg)),
  };
  view.close = source.serve(channel, { doc: 'd', role });
  view.channel = channel;
  return view;
}

describe('live document: snapshot once, then deltas', () => {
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
    edit(source, [{ op: 'insert', at: { after: 'p1' }, blocks: [paragraph('New one.', 'n1')] }]);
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
    edit(source, source.getState().doc.blocks.map(b => ({ op: 'replace', id: b.id, blocks: [paragraph(`Again ${b.id}`, b.id)] })));
    assert.equal(view.got.filter(m => m.t === 'delta').length, 0);
    assert.equal(view.got.filter(m => m.t === 'snapshot').length, 2);
    view.channel.emit({ t: 'ops', batch: { batchId: 'bad', origin: HUMAN, base: source.getState().revision, mode: 'direct', ops: [{ op: 'edit', id: 'nope', find: 'a', replace: 'b' }] } });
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

describe('page cost per edit', () => {
  // One edit as the editor page pays it: the message through the bridge, the copy it patches, and the local
  // apply of the next keystroke, whose per-block checks hit for every block the edit left alone.
  function perEdit(n, mode) {
    const source = createJinshuSource({ key: 'd', defaultDoc: bigDoc(n) });
    let doc = receivedDocument(null, JSON.parse(JSON.stringify({ t: 'snapshot', doc: source.getState().doc })));
    let revision = source.getState().revision;
    let bytes = 0;
    const rounds = 12;
    const step = i => {
      edit(source, [{ op: 'edit', id: 'p5', find: /Paragraph 5|Edit \d+/.exec(plainText(source.getState().doc.blocks[5].runs))[0], replace: `Edit ${i}` }]);
      const state = source.getState();
      const text = mode === 'delta'
        ? JSON.stringify({ t: 'delta', revision: state.revision, base: revision, blocks: [state.doc.blocks[5]] })
        : JSON.stringify({ t: 'snapshot', revision: state.revision, doc: state.doc });
      const t0 = performance.now();
      const msg = JSON.parse(text);
      doc = receivedDocument(doc, msg);
      revision = msg.revision;
      const local = applyOps(doc, [{ op: 'edit', id: 'p6', find: 'Paragraph', replace: 'Paragraph' }]);
      assert.equal(local.problems.filter(p => p.severity === 'error').length, 0);
      bytes = text.length;
      return performance.now() - t0;
    };
    step(0);
    let total = 0;
    for (let i = 1; i <= rounds; i++) total += step(i);
    return { ms: total / rounds, bytes, doc };
  }

  it('at 3,000 blocks a delta costs the page a fraction of a snapshot, and its size does not grow with the document', t => {
    const snap = perEdit(3000, 'snapshot');
    const big = perEdit(3000, 'delta');
    const small = perEdit(300, 'delta');
    t.diagnostic(`3,000 blocks: snapshot ${snap.ms.toFixed(1)} ms/edit (${snap.bytes} B), delta ${big.ms.toFixed(1)} ms/edit (${big.bytes} B); 300 blocks: delta ${small.ms.toFixed(1)} ms/edit`);
    assert.ok(Math.abs(big.bytes - small.bytes) < 16, 'the message is the edited block, whatever the document');
    assert.ok(big.ms * 2 < snap.ms, `delta ${big.ms.toFixed(1)} ms vs snapshot ${snap.ms.toFixed(1)} ms`);
  });
});
