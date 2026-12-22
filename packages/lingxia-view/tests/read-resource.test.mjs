import { test } from 'node:test';
import assert from 'node:assert/strict';
import { decode } from './support/wire.mjs';
import { h, prepare, prepareWindows, commit, discard, describe, reset, configureActions, createView, useRead, takeActionRequests, receiveActionResponse, hasLocalUpdates } from '../src/internal.js';
const texts = buffer => decode(buffer).filter(node => node.tag === 'text').map(node => node.text);
const frames = () => takeActionRequests().map(JSON.parse);
const flush = async () => { await Promise.resolve(); await Promise.resolve(); };
const setup = () => { reset(); configureActions({ __names: ['probe', 'ticks'], __modes: { probe: 'call', ticks: 'stream' } }); return createView({}, {}); };
const answer = (id, value) => receiveActionResponse({ v: 2, kind: 'res', id, ok: true, result: value });

test('requests preserve omitted payloads and distinguish explicit null across reloads', async () => {
  const view = setup(); let resource, params;
  const render = () => { resource = useRead(view.actions.probe, { params: params }); return h('text'); };
  for (const value of [undefined, null, {id:1}, undefined]) {
    params = value;
    describe(render, view);
    const [frame] = frames();
    assert.equal(Object.hasOwn(frame, 'params'), value !== undefined);
    assert.deepEqual(frame.params, value);
    answer(frame.id, 'ok'); await flush();
    describe(render, view); assert.deepEqual(frames(), []);
    const pending = resource.reload(); const [retry] = frames();
    assert.equal(Object.hasOwn(retry, 'params'), value !== undefined);
    assert.deepEqual(retry.params, value);
    answer(retry.id, 'ok'); await pending;
  }
});

test('action references wait for the catalog and reject stale or arbitrary functions', async () => {
  reset(); let request;
  const render = view => { request = useRead(view.actions.probe, { params: {id:1} }); return h('text'); };
  describe(render, createView({}, {})); assert.deepEqual(frames(), []);
  configureActions({__names:['probe'],__modes:{probe:'call'}});
  const view = createView({}, {});
  describe(render, view);
  const [frame] = frames(); assert.equal(frame.method,'probe'); assert.deepEqual(frame.params,{id:1});
  answer(frame.id, {title:'Typed'}); await flush(); assert.equal(request.value.title,'Typed');
  const stale = view.actions.probe, next = setup();
  assert.throws(() => describe(() => { useRead(stale); return h('text'); }, next), /VIEW_READ/);
  assert.throws(() => describe(() => { useRead(async () => 1); return h('text'); }, next), /VIEW_READ/);
});

test('request starts after commit only and survives refinement without duplication', async () => {
  const view = setup(); let request;
  const render = () => { request = useRead(view.actions.probe, { params: { n: 1 } }); return h('text'); };
  prepare(render, view); discard(); assert.deepEqual(frames(), []);
  prepare(render, view); prepareWindows({}); commit();
  const [frame] = frames(); assert.equal(frame.method, 'probe'); assert.equal(request.pending, true);
  answer(frame.id, { n: 1 }); await flush();
  assert.deepEqual(request.value, { n: 1 });
  describe(render, view); assert.deepEqual(frames(), []); assert.equal(hasLocalUpdates(), false);
});

test('replacement ignores out-of-order success and failure; discarded params do not run', async () => {
  const view = setup(); let request;
  const render = n => () => { request = useRead(view.actions.probe, { params: { n } }); return h('text'); };
  describe(render(1), view); const [old] = frames();
  prepare(render(2), view); discard(); assert.deepEqual(frames(), []);
  describe(render(3), view); const [cancel, current] = frames();
  assert.deepEqual([cancel.kind, cancel.id], ['cancel', old.id], 'the superseded load is canceled');
  answer(current.id, 3); await flush(); answer(old.id, 1); await flush();
  assert.equal(request.value, 3);
  const reload = request.reload(); const [retry] = frames();
  receiveActionResponse({ v: 2, kind: 'res', id: retry.id, ok: false, error: { code: 'FAILED', message: 'offline' } }); await reload;
  assert.deepEqual(request.error, { name: 'LxError', code: 'FAILED', message: 'offline' }); assert.equal(request.value, 3); assert.equal(request.stale, true); assert.equal(request.pending, false);
});

test('removal and reset invalidate late results and retained reload handles', async () => {
  const view = setup(); let request;
  describe(() => { request = useRead(view.actions.probe); return h('text'); }, view);
  const [frame] = frames();
  describe(() => h('text'), view);
  assert.deepEqual(frames().map(({ kind, id }) => [kind, id]), [['cancel', frame.id]], 'unmounting cancels the load');
  answer(frame.id, 'late'); await flush();
  assert.equal(request.value, null); assert.equal(hasLocalUpdates(), false);
  await request.reload(); assert.deepEqual(frames(), []);
  describe(() => { request = useRead(view.actions.probe); return h('text'); }, view);
  reset(); await flush(); assert.equal(hasLocalUpdates(), false);
});

test('catalog arrival starts a waiting request and catalog replacement retries', async () => {
  reset(); let request;
  const render = view => { request = useRead(view.actions.probe); return h('text'); };
  describe(render, createView({}, {})); assert.deepEqual(frames(), []);
  configureActions({ __names: ['probe'], __modes: { probe: 'call' } });
  describe(render, createView({}, {}));
  const [old] = frames();
  configureActions({ __names: ['probe'], __modes: { probe: 'call' } });
  describe(render, createView({}, {})); const [fresh] = frames();
  await flush(); answer(fresh.id, 'fresh'); await flush();
  assert.equal(request.value, 'fresh'); assert.notEqual(old.id, fresh.id);
});

test('foreign actions, bad options and render-time reload are rejected without issuing requests', () => {
  const view = setup();
  for (const render of [
    () => { useRead(view.actions['host.call']); return h('text'); },
    () => { useRead(view.actions.missing); return h('text'); },
    () => { useRead(view.actions.probe, { param: 1 }); return h('text'); },
    () => { useRead(view.actions.probe, { enabled: 'yes' }); return h('text'); },
    () => { useRead(view.actions.probe).reload(); return h('text'); },
  ]) { assert.throws(() => prepare(render, view), /VIEW_READ|VIEW_RENDER|VIEW_ACTION: `(host\.call|missing)` is not an action/); discard(); assert.deepEqual(frames(), []); }
});

test('reload keeps the previous value visible and marks it stale until the reply lands', async () => {
  const view = setup(); let request;
  const render = () => { request = useRead(view.actions.probe); return h('text', {}, String(request.value)); };
  describe(render, view); answer(frames()[0].id, 'first'); await flush();
  assert.equal(request.value, 'first'); assert.equal(request.stale, false);
  const reload = request.reload(); const [retry] = frames();
  assert.equal(request.pending, true); assert.equal(request.stale, true); assert.equal(request.value, 'first');
  answer(retry.id, 'second'); await reload;
  assert.equal(request.value, 'second'); assert.equal(request.stale, false); assert.equal(request.error, null);
});

test('enabled: false holds a request off until it turns true', async () => {
  const view = setup(); let request, enabled = false;
  const render = () => { request = useRead(view.actions.probe, { enabled }); return h('text'); };
  describe(render, view); await flush();
  assert.deepEqual(frames(), []); assert.equal(request.status, 'idle'); assert.equal(request.pending, false);
  await request.reload(); assert.deepEqual(frames(), [], 'reload waits for enabled too');
  enabled = true; describe(render, view); await flush();
  const [frame] = frames(); answer(frame.id, 'on'); await flush();
  assert.deepEqual([request.status, request.value], ['done', 'on']);
});

test('a request on a streaming action holds its latest item, then its result', async () => {
  const view = setup(); let request;
  describe(() => { request = useRead(view.actions.ticks, { params: { from: 1 } }); return h('text'); }, view); await flush();
  const [frame] = frames(); assert.deepEqual(frame.params, { from: 1 });
  assert.equal(request.status, 'pending');
  receiveActionResponse({ v: 2, kind: 'event', id: frame.id, seq: 0, payload: 1 });
  receiveActionResponse({ v: 2, kind: 'event', id: frame.id, seq: 1, payload: 2 });
  assert.deepEqual([request.status, request.value, request.pending], ['streaming', 2, true]);
  answer(frame.id, 'end'); await flush();
  assert.deepEqual([request.status, request.value, request.result, request.pending], ['done', 2, 'end', false]);
});

test('changing params hides the previous query value before commit, keeps it on discard, and updates child readers', async () => {
  const view = setup();
  let id = 1, request;
  function Detail({ read }) {
    return h('text', {}, `${read.status}:${read.stale}:${read.value ?? ''}`);
  }
  const render = () => {
    request = useRead(view.actions.probe, { params: { id } });
    return h('view', {}, h('text', {}, `id=${id}`), h(Detail, { read: request }));
  };

  // Query 1 completes
  describe(render, view);
  const [f1] = frames();
  answer(f1.id, 'detail-1'); await flush();
  assert.deepEqual(texts(describe(render, view)), ['id=1', 'done:false:detail-1']);

  // Switch to Query 2, prepare only (before commit)
  id = 2;
  const preview = prepare(render, view);
  assert.deepEqual(frames(), [], 'no request fires before commit');
  assert.deepEqual(texts(preview), ['id=2', 'pending:false:'], 'pre-commit render hides Query 1 value');

  // Discarding the candidate keeps Query 1 intact
  discard();
  assert.deepEqual(frames(), []);
  assert.deepEqual([request.status, request.stale, request.value], ['done', false, 'detail-1']);
  id = 1;
  assert.deepEqual(texts(describe(render, view)), ['id=1', 'done:false:detail-1']);

  // Commit Query 2
  id = 2;
  const beforeCommit = prepare(render, view);
  assert.deepEqual(texts(beforeCommit), ['id=2', 'pending:false:']);
  commit();
  const [f2] = frames();
  assert.deepEqual(f2.params, { id: 2 });
  assert.deepEqual([request.status, request.stale, request.value], ['pending', false, null]);
  answer(f2.id, 'detail-2'); await flush();
  assert.deepEqual(texts(describe(render, view)), ['id=2', 'done:false:detail-2']);
});

test('reloading a streaming read that emits no items preserves the prior value with stale: true', async () => {
  const view = setup(); let request;
  const render = () => { request = useRead(view.actions.ticks, { params: { from: 1 } }); return h('text'); };
  describe(render, view);
  const [f1] = frames();
  receiveActionResponse({ v: 2, kind: 'event', id: f1.id, seq: 0, payload: 'old' });
  answer(f1.id, 'r1'); await flush();
  assert.deepEqual([request.status, request.value, request.result, request.stale], ['done', 'old', 'r1', false]);

  // Same-params reload where the new stream returns immediately without emitting any item
  const p = request.reload();
  const [f2] = frames();
  assert.deepEqual([request.status, request.value, request.result, request.stale], ['pending', 'old', null, true]);
  answer(f2.id, 'r2'); await p;
  assert.deepEqual([request.status, request.value, request.result, request.stale], ['done', 'old', 'r2', true]);
});
