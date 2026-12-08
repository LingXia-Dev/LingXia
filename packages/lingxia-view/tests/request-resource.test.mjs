import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, prepare, prepareWindows, commit, discard, describe, reset, configureActions, createView, useRequest, takeActionRequests, receiveActionResponse, hasLocalUpdates } from '../src/internal.js';
const frames = () => takeActionRequests().map(JSON.parse);
const flush = async () => { await Promise.resolve(); await Promise.resolve(); };
const setup = () => { reset(); configureActions({ __names: ['probe', 'ticks'], __modes: { probe: 'call', ticks: 'stream' } }); return createView({}, {}); };
const answer = (id, value) => receiveActionResponse({ v: 2, kind: 'res', id, ok: true, result: value });

test('requests preserve omitted payloads and distinguish explicit null across reloads', async () => {
  const view = setup(); let resource, params;
  const render = () => { resource = useRequest(view.actions.probe, { params: params }); return h('text'); };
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
  const render = view => { request = useRequest(view.actions.probe, { params: {id:1} }); return h('text'); };
  describe(render, createView({}, {})); assert.deepEqual(frames(), []);
  configureActions({__names:['probe'],__modes:{probe:'call'}});
  const view = createView({}, {});
  describe(render, view);
  const [frame] = frames(); assert.equal(frame.method,'probe'); assert.deepEqual(frame.params,{id:1});
  answer(frame.id, {title:'Typed'}); await flush(); assert.equal(request.value.title,'Typed');
  const stale = view.actions.probe, next = setup();
  assert.throws(() => describe(() => { useRequest(stale); return h('text'); }, next), /VIEW_REQUEST/);
  assert.throws(() => describe(() => { useRequest(async () => 1); return h('text'); }, next), /VIEW_REQUEST/);
});

test('request starts after commit only and survives refinement without duplication', async () => {
  const view = setup(); let request;
  const render = () => { request = useRequest(view.actions.probe, { params: { n: 1 } }); return h('text'); };
  prepare(render, view); discard(); assert.deepEqual(frames(), []);
  prepare(render, view); prepareWindows({}); commit();
  const [frame] = frames(); assert.equal(frame.method, 'probe'); assert.equal(request.pending, true);
  answer(frame.id, { n: 1 }); await flush();
  assert.deepEqual(request.value, { n: 1 });
  describe(render, view); assert.deepEqual(frames(), []); assert.equal(hasLocalUpdates(), false);
});

test('replacement ignores out-of-order success and failure; discarded params do not run', async () => {
  const view = setup(); let request;
  const render = n => () => { request = useRequest(view.actions.probe, { params: { n } }); return h('text'); };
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
  describe(() => { request = useRequest(view.actions.probe); return h('text'); }, view);
  const [frame] = frames();
  describe(() => h('text'), view);
  assert.deepEqual(frames().map(({ kind, id }) => [kind, id]), [['cancel', frame.id]], 'unmounting cancels the load');
  answer(frame.id, 'late'); await flush();
  assert.equal(request.value, null); assert.equal(hasLocalUpdates(), false);
  await request.reload(); assert.deepEqual(frames(), []);
  describe(() => { request = useRequest(view.actions.probe); return h('text'); }, view);
  reset(); await flush(); assert.equal(hasLocalUpdates(), false);
});

test('catalog arrival starts a waiting request and catalog replacement retries', async () => {
  reset(); let request;
  const render = view => { request = useRequest(view.actions.probe); return h('text'); };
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
    () => { useRequest(view.actions['host.call']); return h('text'); },
    () => { useRequest(view.actions.missing); return h('text'); },
    () => { useRequest(view.actions.probe, { param: 1 }); return h('text'); },
    () => { useRequest(view.actions.probe, { enabled: 'yes' }); return h('text'); },
    () => { useRequest(view.actions.probe).reload(); return h('text'); },
  ]) { assert.throws(() => prepare(render, view), /VIEW_REQUEST|VIEW_RENDER|VIEW_ACTION: `(host\.call|missing)` is not an action/); discard(); assert.deepEqual(frames(), []); }
});

test('reload keeps the previous value visible and marks it stale until the reply lands', async () => {
  const view = setup(); let request;
  const render = () => { request = useRequest(view.actions.probe); return h('text', {}, String(request.value)); };
  describe(render, view); answer(frames()[0].id, 'first'); await flush();
  assert.equal(request.value, 'first'); assert.equal(request.stale, false);
  const reload = request.reload(); const [retry] = frames();
  assert.equal(request.pending, true); assert.equal(request.stale, true); assert.equal(request.value, 'first');
  answer(retry.id, 'second'); await reload;
  assert.equal(request.value, 'second'); assert.equal(request.stale, false); assert.equal(request.error, null);
});

test('enabled: false holds a request off until it turns true', async () => {
  const view = setup(); let request, enabled = false;
  const render = () => { request = useRequest(view.actions.probe, { enabled }); return h('text'); };
  describe(render, view); await flush();
  assert.deepEqual(frames(), []); assert.equal(request.status, 'idle'); assert.equal(request.pending, false);
  await request.reload(); assert.deepEqual(frames(), [], 'reload waits for enabled too');
  enabled = true; describe(render, view); await flush();
  const [frame] = frames(); answer(frame.id, 'on'); await flush();
  assert.deepEqual([request.status, request.value], ['done', 'on']);
});

test('a request on a streaming action holds its latest item, then its result', async () => {
  const view = setup(); let request;
  describe(() => { request = useRequest(view.actions.ticks, { params: { from: 1 } }); return h('text'); }, view); await flush();
  const [frame] = frames(); assert.deepEqual(frame.params, { from: 1 });
  assert.equal(request.status, 'pending');
  receiveActionResponse({ v: 2, kind: 'event', id: frame.id, seq: 0, payload: 1 });
  receiveActionResponse({ v: 2, kind: 'event', id: frame.id, seq: 1, payload: 2 });
  assert.deepEqual([request.status, request.value, request.pending], ['streaming', 2, true]);
  answer(frame.id, 'end'); await flush();
  assert.deepEqual([request.status, request.value, request.result, request.pending], ['done', 2, 'end', false]);
});
