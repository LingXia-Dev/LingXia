import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  h, listTag, prepare, prepareWindows, commit, discard, reset, describe, useChannel,
  useLocal, configureActions, createView, takeActionRequests, receiveActionResponse,
  hasLocalUpdates, useView,
} from '../src/internal.js';

const flush = async () => { await Promise.resolve(); await Promise.resolve(); };
const requests = () => takeActionRequests().map(JSON.parse);
function setup() {
  reset();
  configureActions({ __names: ['ticker'], __modes: { ticker: 'call' } });
  return createView({}, {});
}
function ack(id, extra = {}) { receiveActionResponse({ v: 2, kind: 'ch.ack', id, ok: true, ...extra }); }

test('resource opens only after commit and survives redraw/window refinement without reopening', async () => {
  const view = setup(); let session, latest;
  const render = () => {
    latest = useLocal('');
    session = useChannel(useView().actions.ticker, { params: undefined, onData: value => latest.set(value) });
    return h('text', {}, latest.value);
  };
  prepare(render, view); assert.deepEqual(requests(), []); discard();
  prepare(render, view); prepareWindows({}); commit();
  const [open] = requests(); assert.equal(open.kind, 'ch.open');
  assert.equal(Object.hasOwn(open, 'params'), false, 'omitted channel params stay omitted');
  assert.equal(hasLocalUpdates(), true);
  ack(open.id); await flush(); assert.equal(session.status, 'connected');
  receiveActionResponse({ v: 2, kind: 'ch.data', id: open.id, seq: 0, payload: 'tick' });
  assert.equal(latest.value, 'tick');
  describe(render, view); prepareWindows({}); commit();
  assert.deepEqual(requests(), []); assert.equal(hasLocalUpdates(), false);
  describe(() => h('text', {}, 'gone'), view);
  assert.equal(requests()[0].kind, 'ch.close');
  assert.throws(() => session.send('stale'), { code: 'BRIDGE_STREAM_CLOSED' });
});

test('late acknowledgement after removal closes instead of invoking old callbacks', async () => {
  const view = setup(); let calls = 0;
  describe(() => { useChannel(useView().actions.ticker, { params: undefined, onData() { calls++; } }); return h('text'); }, view);
  const [open] = requests();
  describe(() => h('text'), view);
  ack(open.id); await flush();
  assert.equal(requests()[0].kind, 'ch.close');
  assert.equal(receiveActionResponse({ v: 2, kind: 'ch.data', id: open.id, seq: 0, payload: 1 }), false);
  assert.equal(calls, 0);
});

test('rejected automatic open reports state, manual reconnect works and close stays closed across redraw', async () => {
  const view = setup(); let session;
  const render = () => { session = useChannel(useView().actions.ticker, { params: undefined, onData() {} }); return h('text'); };
  describe(render, view); const [open] = requests();
  ack(open.id, { ok: false, error: { code: 'FAILED', message: 'offline' } }); await flush();
  assert.deepEqual(session.error, { name: 'LxError', code: 'FAILED', message: 'offline' }); assert.notEqual(session.status, 'connecting');
  const connected = session.connect(); const [retry] = requests(); ack(retry.id); await connected;
  assert.equal(session.status, 'connected'); assert.equal(session.error, null);
  session.close(); assert.equal(requests().length, 1);
  describe(render, view); assert.deepEqual(requests(), []);
  assert.notEqual(session.status, 'connected');
});

test('parameter replacement only takes effect on commit and old close cannot disconnect new resource', async () => {
  const view = setup(); let session;
  const render = symbol => () => {
    session = useChannel(useView().actions.ticker, { params: { symbol }, onData() {} });
    return h('text');
  };
  describe(render('A'), view); const [first] = requests(); ack(first.id); await flush();
  prepare(render('B'), view); discard(); assert.deepEqual(requests(), []); assert.equal(session.status, 'connected');
  describe(render('B'), view); const frames = requests();
  assert.deepEqual(frames.map(x => x.kind), ['ch.close', 'ch.open']);
  ack(frames[1].id); await flush(); assert.equal(session.status, 'connected');
  reset(); await flush();
  assert.throws(() => session.send('stale'), { code: 'BRIDGE_STREAM_CLOSED' });
});

test('channels are scoped per component and render-time connection mutation is forbidden', () => {
  const view = setup();
  const Row = () => { useChannel(useView().actions.ticker, { params: undefined, onData() {} }); return h('text'); };
  describe(() => h('view', {}, h(Row, { key: 'a' }), h(Row, { key: 'b' })), view);
  assert.equal(requests().length, 2);
  for (const method of ['send', 'close', 'connect']) {
    assert.throws(() => describe(() => {
      const session = useChannel(useView().actions.ticker, { params: undefined, onData() {} }); session[method]();
      return h('text');
    }, view), /during render/);
  }
  assert.deepEqual(requests(), []);
});

test('list refinement retains resources with row state and shrinking closes removed rows', async () => {
  const view = setup(); let count = 3;
  const window = (start, end) => ({ root: { start, end, leading: start * 100, trailing: (count - end) * 100 } });
  const Row = ({ i }) => {
    useChannel(useView().actions.ticker, { params: { i }, onData() {} }); return h('text', {}, i);
  };
  const render = () => h(listTag, { count, height: () => 100, row: i => h(Row, { key: String(i), i }) });
  prepare(render, view, window(0, 1)); prepareWindows(window(0, 2)); commit();
  const first = requests(); assert.equal(first.length, 2);
  for (const open of first) ack(open.id); await flush();
  prepare(render, view, window(0, 2)); commit();
  prepareWindows(window(1, 3)); commit();
  const [third] = requests(); assert.equal(third.kind, 'ch.open');
  ack(third.id); await flush();
  prepareWindows(window(0, 2)); commit(); assert.deepEqual(requests(), []);
  count = 1; prepare(render, view, window(0, 1)); commit();
  const closed = requests(); assert.equal(closed.length, 2);
  assert.ok(closed.every(frame => frame.kind === 'ch.close'));
});

test('callbacks change only at commit and a reset invalidates pending resource opens', async () => {
  const view = setup(), seen = [];
  const render = label => () => {
    useChannel(useView().actions.ticker, { params: undefined, onData: value => seen.push([label, value]) }); return h('text');
  };
  describe(render('A'), view); const [open] = requests(); ack(open.id); await flush();
  prepare(render('B'), view); discard();
  receiveActionResponse({ v: 2, kind: 'ch.data', id: open.id, seq: 0, payload: 1 });
  describe(render('B'), view);
  receiveActionResponse({ v: 2, kind: 'ch.data', id: open.id, seq: 1, payload: 2 });
  assert.deepEqual(seen, [['A', 1], ['B', 2]]);
  assert.deepEqual(requests(), []);
  reset();
  const next = setup(); describe(render('C'), next); const [pending] = requests();
  reset(); await flush();
  assert.equal(receiveActionResponse({ v: 2, kind: 'ch.ack', id: pending.id, ok: true }), false);
  assert.deepEqual(requests(), []); assert.deepEqual(seen, [['A', 1], ['B', 2]]);
});

test('a send-only channel needs no onData and requires explicit params', async () => {
  const view = setup(); let session;
  describe(() => { session = useChannel(useView().actions.ticker, { params: { room: 'a' } }); return h('text'); }, view);
  const [open] = requests(); assert.deepEqual(open.params, { room: 'a' }); ack(open.id); await flush();
  session.send('hello');
  assert.equal(requests()[0].payload, 'hello');
  assert.throws(() => describe(() => { useChannel(useView().actions.ticker, { onData: 'nope' }); return h('text'); }, view), /VIEW_CHANNEL: onData is a function/);
});

test("a new session starts empty: room B never reads room A's message, at render or after", async () => {
  const view = setup(); let room = 'A'; let seen;
  const render = () => {
    const session = useChannel(useView().actions.ticker, { params: { room } });
    seen = { status: session.status, value: session.value, error: session.error };
    return h('text', {}, String(session.value));
  };
  describe(render, view); const [a] = requests();
  ack(a.id); await flush();
  receiveActionResponse({ v: 2, kind: 'ch.data', id: a.id, seq: 0, payload: 'A' });
  describe(render, view); assert.deepEqual(seen, { status: 'connected', value: 'A', error: null });

  room = 'B';
  describe(render, view);
  assert.deepEqual(seen, { status: 'connecting', value: null, error: null }, 'the render that names B');
  const [closeA, b] = requests(); assert.equal(closeA.kind, 'ch.close'); assert.equal(b.kind, 'ch.open');
  describe(render, view); assert.deepEqual(seen, { status: 'connecting', value: null, error: null }, 'before B acknowledges');
  ack(b.id); await flush();
  describe(render, view); assert.deepEqual(seen, { status: 'connected', value: null, error: null }, 'after, with no B message yet');
  assert.equal(receiveActionResponse({ v: 2, kind: 'ch.data', id: a.id, seq: 1, payload: 'late A' }), false);
  receiveActionResponse({ v: 2, kind: 'ch.data', id: b.id, seq: 0, payload: 'B' });
  describe(render, view); assert.equal(seen.value, 'B');

  room = 'C';
  describe(render, view); const [, c] = requests();
  ack(c.id, { ok: false, error: { code: 'FAILED', message: 'no room' } }); await flush();
  describe(render, view); assert.equal(seen.status, 'failed'); assert.equal(seen.value, null);

  room = 'A';
  describe(render, view);
  assert.deepEqual(seen, { status: 'connecting', value: null, error: null }, "back to A: neither B's message nor C's error");
  const [a2] = requests(); ack(a2.id); await flush();
  receiveActionResponse({ v: 2, kind: 'ch.data', id: a2.id, seq: 0, payload: 'A again' });
  describe(render, view); assert.equal(seen.value, 'A again');
});

test('with onData, each session delivers only its own messages, once', async () => {
  const view = setup(); let room = 'A'; const got = [];
  const render = () => { useChannel(useView().actions.ticker, { params: { room }, onData: v => got.push(v) }); return h('text'); };
  describe(render, view); const [a] = requests(); ack(a.id); await flush();
  receiveActionResponse({ v: 2, kind: 'ch.data', id: a.id, seq: 0, payload: 'A' });
  room = 'B'; describe(render, view); const [, b] = requests();
  receiveActionResponse({ v: 2, kind: 'ch.data', id: a.id, seq: 1, payload: 'late A' });
  ack(b.id); await flush();
  receiveActionResponse({ v: 2, kind: 'ch.data', id: b.id, seq: 0, payload: 'B' });
  assert.deepEqual(got, ['A', 'B']);
});
