import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, prepare, prepareWindows, commit, discard, describe, reset, configureActions, createView, useAction, takeActionRequests, receiveActionResponse, hasLocalUpdates } from '../src/internal.js';
const frames = () => takeActionRequests().map(JSON.parse);
const flush = async () => { await Promise.resolve(); await Promise.resolve(); };
const setup = () => { reset(); configureActions({ __names: ['ticks', 'echo'], __modes: { ticks: 'stream', echo: 'call' } }); return createView({}, {}); };
const event = (id, seq, payload) => receiveActionResponse({ v: 2, kind: 'event', id, seq, payload });
const end = (id, result) => receiveActionResponse({ v: 2, kind: 'res', id, ok: true, result });

test('stream action references preserve commit ownership and typed payload transport', async () => {
  reset(); let stream; const values = [];
  const render = view => { stream = useAction(view.actions.ticks, {onData:value=>values.push(value)}); return h('text'); };
  describe(render, createView({}, {})); assert.equal(stream.status,'idle');
  configureActions({__names:['ticks'],__modes:{ticks:'stream'}});
  const view = createView({}, {});
  prepare(render, view); discard(); stream.run({count:1}); assert.deepEqual(frames(),[]);
  describe(render, view); stream.run({count:2});
  const [frame] = frames(); assert.equal(frame.method,'ticks'); assert.deepEqual(frame.params,{count:2});
  event(frame.id,0,{token:'hello'}); end(frame.id,2); await flush();
  assert.deepEqual(values,[{token:'hello'}]); assert.equal(stream.result,2);
  const stale = view.actions.ticks, next = setup();
  assert.throws(() => describe(() => { useAction(stale, {onData(){}}); return h('text'); },next),/VIEW_ACTION: expected an action from view.actions/);
});

test('a streaming action runs only after commit, retains callbacks across redraw and returns its result', async () => {
  const view = setup(), seen = []; let stream;
  const render = label => () => { stream = useAction(view.actions.ticks, { onData: value => seen.push([label, value]) }); return h('text'); };
  prepare(render('abandoned'), view); discard(); stream.run(); assert.deepEqual(frames(), []);
  describe(render('first'), view); assert.deepEqual(frames(), []);
  stream.run({ count: 2 }); const [request] = frames();
  event(request.id, 0, 1);
  prepare(render('discarded'), view); discard(); event(request.id, 1, 2);
  describe(render('next'), view); prepareWindows({}); commit(); event(request.id, 2, 3);
  assert.deepEqual(seen, [['first', 1], ['first', 2], ['next', 3]]);
  assert.deepEqual(frames(), []);
  end(request.id, 'done'); await flush();
  assert.equal(stream.status, 'done'); assert.equal(stream.result, 'done');
});

test('a stream holds its latest value without onData, and a restart clears it', async () => {
  const view = setup(); let stream;
  describe(() => { stream = useAction(view.actions.ticks); return h('text'); }, view);
  assert.equal(stream.value, null);
  stream.run(); const [first] = frames();
  event(first.id, 0, { loaded: 1 }); event(first.id, 1, { loaded: 2 });
  assert.deepEqual(stream.value, { loaded: 2 });
  stream.run(); const [, second] = frames();
  assert.equal(stream.value, null, 'a restart starts empty');
  end(second.id, 'done'); await flush();
  assert.deepEqual([stream.status, stream.value], ['done', null]);
});

test('restart cancels old stream and ignores its late events and rejection', async () => {
  const view = setup(), seen = []; let stream;
  describe(() => { stream = useAction(view.actions.ticks, { onData: value => seen.push(value) }); return h('text'); }, view);
  stream.run(); const [old] = frames();
  stream.run(); const [cancel, next] = frames(); assert.equal(cancel.id, old.id); assert.equal(cancel.kind, 'cancel');
  await flush(); assert.equal(stream.status, 'pending', 'pending until the first item');
  assert.equal(event(old.id, 0, 'old'), false); event(next.id, 0, 'new'); assert.deepEqual(seen, ['new']);
  assert.equal(stream.status, 'streaming');
  stream.cancel(); stream.cancel(); assert.equal(frames().length, 1);
  await flush(); assert.equal(stream.status, 'canceled'); assert.equal(stream.error, null);
});

test('scope removal cancels without local updates and stale start cannot reopen', async () => {
  const view = setup(); let stream;
  describe(() => { stream = useAction(view.actions.ticks, { onData() {} }); return h('text'); }, view);
  stream.run(); frames();
  describe(() => h('text'), view); assert.equal(frames()[0].kind, 'cancel');
  await flush(); assert.equal(hasLocalUpdates(), false);
  stream.run(); assert.deepEqual(frames(), []);
});

test('callback failure stops its producer and catalog replacement invalidates ownership', async () => {
  const view = setup(); let stream;
  const render = view => { stream = useAction(view.actions.ticks, { onData() { throw Error('bad payload'); } }); return h('text'); };
  describe(render, view); stream.run(); const [request] = frames(); event(request.id, 0, 1);
  await flush(); assert.equal(stream.status, 'failed'); assert.deepEqual(stream.error, { name: 'LxError', code: 'E_INTERNAL', message: 'bad payload', data: { code: 'VIEW_ERROR', message: 'bad payload' } });
  assert.equal(frames()[0].kind, 'cancel');
  stream.run(); frames();
  configureActions({ __names: ['ticks'], __modes: { ticks: 'stream' } });
  describe(render, createView({}, {})); await flush();
  assert.equal(stream.status, 'idle'); assert.equal(stream.error, null);
  stream.run(); assert.equal(frames()[0].method, 'ticks');
  reset(); await flush(); assert.equal(hasLocalUpdates(), false);
});

test('invalid methods, options and render mutations never issue requests', () => {
  const view = setup();
  for (const method of ['echo', 'host.ticks', 'missing']) {
    assert.throws(() => prepare(() => { useAction(view.actions[method], { onData() {} }); return h('text'); }, view), /VIEW_ACTION/);
    discard();
  }
  assert.throws(() => prepare(() => { useAction(view.actions.ticks, { onData() {} }).run(); return h('text'); }, view), /VIEW_RENDER/);
  discard();
  assert.deepEqual(frames(), []);
});

test('a stream without onData still reports its result', async () => {
  const view = setup(); let stream;
  describe(() => { stream = useAction(view.actions.ticks); return h('text'); }, view);
  stream.run(); const [request] = frames();
  event(request.id, 0, 'ignored'); end(request.id, 'done'); await flush();
  assert.equal(stream.status, 'done'); assert.equal(stream.result, 'done');
  assert.throws(() => describe(() => { useAction(view.actions.ticks, { onData: 1 }); return h('text'); }, view), /VIEW_ACTION: onData is a function/);
});

test('a stream refuses a second iterator', () => {
  const view = setup();
  const stream = view.actions.ticks();
  stream[Symbol.asyncIterator]();
  assert.throws(() => stream[Symbol.asyncIterator](), /VIEW_STREAM: only one iterator is allowed/);
  stream.cancel(); frames();
});

test("onData throwing settles that run with the same failure, and sends one cancel", async () => {
  const view = setup(); let stream; let fail = true;
  describe(() => { stream = useAction(view.actions.ticks, { onData() { if (fail) throw Error('parse'); } }); return h('text'); }, view);
  const running = stream.run(); const [request] = frames(); event(request.id, 0, 1);
  const outcome = await running;
  assert.equal(outcome.ok, false);
  assert.deepEqual(outcome.error, stream.error);
  assert.equal(outcome.error.message, 'parse');
  assert.deepEqual(frames().map(f => f.kind), ['cancel']);

  // A user cancel is still E_ABORT; and an old failure never reaches the next run's state.
  fail = false;
  const canceled = stream.run(); const [next] = frames(); event(next.id, 0, 1);
  stream.cancel(); const result = await canceled;
  assert.equal(result.error.code, 'E_ABORT'); assert.equal(stream.status, 'canceled'); assert.equal(stream.error, null);
});
