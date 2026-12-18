import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, prepare, commit, describe, dispatch, reset, configureActions, createView, useAction, useRead, takeActionRequests, receiveActionResponse } from '../src/internal.js';
import { isLxError } from '../src/runtime/errors.js';
import { decode } from './support/wire.mjs';

const frames = () => takeActionRequests().map(JSON.parse);
const flush = async () => { for (let i = 0; i < 6; i++) await Promise.resolve(); };
const setup = () => { reset(); configureActions({ __names: ['save', 'feed'], __modes: { save: 'call', feed: 'stream' } }); return createView({}, {}); };
const reply = (id, value) => receiveActionResponse({ v: 2, kind: 'res', id, ok: true, result: value });
const render = (page, view) => { const out = decode(prepare(page, view)); commit(); return out; };
const byId = (nodes, id) => nodes.find(node => node.testId === id);

test('a signal after the payload cancels the call: Logic is told, the call rejects with the reason', async () => {
  const view = setup();
  describe(() => h('text'), view);
  const controller = new AbortController();
  const call = view.actions.save({ n: 1 }, { signal: controller.signal });
  const [frame] = frames();
  assert.deepEqual(frame.params, { n: 1 });
  controller.abort('stop');
  assert.deepEqual(frames().map(({ kind, id }) => [kind, id]), [['cancel', frame.id]]);
  await assert.rejects(call, reason => reason === 'stop');
  reply(frame.id, 'late');
  await assert.rejects(view.actions.save(undefined, { signal: controller.signal }), reason => reason === 'stop', 'an aborted signal cancels before anything is sent');
  assert.deepEqual(frames(), []);
});

test('only the second argument is options, and bad options are refused', () => {
  const view = setup();
  describe(() => h('text'), view);
  const { signal } = new AbortController();
  assert.throws(() => view.actions.save({ signal }), /options second/);
  void view.actions.save(undefined, { signal });
  void view.actions.save({ signal: undefined });
  void view.actions.save({ signal: 'mine', n: 2 });
  assert.deepEqual(frames().map(frame => frame.params), [undefined, {}, { signal: 'mine', n: 2 }]);
  assert.throws(() => view.actions.save({ n: 1 }, { signal: 'x' }), /VIEW_ACTION: call options are \{ signal\?: AbortSignal \}/);
  assert.throws(() => view.actions.save({ n: 1 }, { timeout: 5 }), /VIEW_ACTION: call options/);
  assert.throws(() => view.actions.save(1, {}, 2), /VIEW_ACTION: expected \(payload\?, \{ signal\? \}\)/);
});

test('an action or a run as a press handler is called without the press', () => {
  const view = setup();
  let save;
  const nodes = render(() => { save = useAction(view.actions.save); return h('view', {},
    h('button', { 'data-testid': 'plain', onClick: view.actions.save }, 'Save'),
    h('button', { 'data-testid': 'run', onClick: save.run }, 'Run')); }, view);
  dispatch(byId(nodes, 'plain').props.onClick, undefined, 3);
  dispatch(byId(nodes, 'run').props.onClick, undefined, 4);
  assert.deepEqual(frames().map(frame => [frame.method, frame.params]), [['save', undefined], ['save', undefined]]);
});

test('useAction cancels its call: Logic is told, the status is canceled, and run resolves E_ABORT', async () => {
  const view = setup();
  let save;
  describe(() => { save = useAction(view.actions.save); return h('text'); }, view);
  const outcome = save.run({ n: 1 });
  const [frame] = frames();
  assert.equal(save.status, 'pending');
  save.cancel();
  assert.deepEqual(frames().map(({ kind, id }) => [kind, id]), [['cancel', frame.id]]);
  const result = await outcome;
  assert.equal(result.ok, false);
  assert.equal(isLxError(result.error, 'E_ABORT'), true);
  await flush();
  assert.equal(save.status, 'canceled');
  assert.equal(save.error, null);
});

test('useAction run takes a signal: aborting it is a cancel', async () => {
  const view = setup();
  let save;
  describe(() => { save = useAction(view.actions.save); return h('text'); }, view);
  const controller = new AbortController();
  const outcome = save.run({ n: 1 }, { signal: controller.signal });
  const [frame] = frames();
  controller.abort('the user left');
  assert.deepEqual(frames().map(({ kind, id }) => [kind, id]), [['cancel', frame.id]]);
  const result = await outcome;
  assert.equal(result.error.code, 'E_ABORT', 'any abort reason is a cancel to the resource');
  await flush();
  assert.equal(save.status, 'canceled');
});

test('useAction run whose signal times out fails with E_TIMEOUT', async () => {
  const view = setup();
  let save;
  describe(() => { save = useAction(view.actions.save); return h('text'); }, view);
  const controller = new AbortController();
  const outcome = save.run({ n: 1 }, { signal: controller.signal });
  frames();
  controller.abort(new DOMException('The operation timed out', 'TimeoutError'));
  const result = await outcome;
  assert.equal(result.error.code, 'E_TIMEOUT');
  await flush();
  assert.equal(save.status, 'failed');
  assert.equal(save.error.code, 'E_TIMEOUT');
});

test('unmounting cancels the calls its hooks have in flight, and a new request cancels the old one', async () => {
  const view = setup();
  let shown = true, page = 1, save;
  const Panel = () => {
    save = useAction(view.actions.save);
    useRead(view.actions.save, { params: { page } });
    return h('text', {}, 'panel');
  };
  const root = () => h('view', {}, shown ? h(Panel, {}) : null);
  describe(root, view);
  await flush();
  const [load] = frames();
  page = 2;
  describe(root, view);
  await flush();
  assert.deepEqual(frames().map(({ kind, id, params }) => kind === 'cancel' ? [kind, id] : [kind, params]), [['cancel', load.id], ['req', { page: 2 }]]);
  void save.run({ n: 1 });
  const [call] = frames();
  shown = false;
  describe(root, view);
  const cancels = frames().filter(frame => frame.kind === 'cancel').map(frame => frame.id);
  assert.ok(cancels.includes(call.id), 'the run in flight is canceled');
  assert.equal(cancels.length, 2, 'and the request in flight');
  const late = await save.run({ n: 2 });
  assert.equal(late.ok, false);
  assert.equal(late.error.code, 'E_ABORT', 'a run after unmount is a cancel, not a failure');
  assert.deepEqual(frames(), [], 'and sends nothing');
});

test('a stream takes a signal: aborting it cancels the stream', async () => {
  const view = setup();
  describe(() => h('text'), view);
  const controller = new AbortController();
  const stream = view.actions.feed({ topic: 'a' }, { signal: controller.signal });
  const [frame] = frames();
  controller.abort('enough');
  assert.deepEqual(frames().map(({ kind, id }) => [kind, id]), [['cancel', frame.id]]);
  await assert.rejects(stream.result, reason => reason === 'enough');
});

test('a shared frozen abort reason settles every request without annotating the caller error', async () => {
  const view = setup();
  describe(() => h('text'), view);
  const controller = new AbortController();
  const reason = Object.freeze(new Error('stop'));
  const calls = [1, 2].map(n => view.actions.save(n, { signal: controller.signal }));
  const sent = frames();
  controller.abort(reason);
  assert.deepEqual(frames().map(({ kind, id }) => ({ kind, id })), sent.map(({ id }) => ({ kind: 'cancel', id })));
  for (const call of calls) await assert.rejects(call, error => error === reason);
  for (const { id } of sent) assert.equal(reply(id, 'late'), false);
  assert.equal('action' in reason, false);
  assert.deepEqual(frames(), []);
});

test('run preserves empty business objects and returns an outcome for misplaced options', async () => {
  const view = setup();
  let save;
  describe(() => { save = useAction(view.actions.save); return h('text'); }, view);
  for (const signal of [undefined, 'mine']) {
    const outcome = save.run({ signal });
    const [frame] = frames();
    assert.deepEqual(frame.params, signal === undefined ? {} : { signal });
    reply(frame.id, 'ok');
    assert.equal((await outcome).ok, true);
  }
  const controller = new AbortController();
  const invalid = await save.run({ signal: controller.signal });
  assert.equal(invalid.ok, false);
  assert.match(invalid.error.message, /options second/);
  assert.deepEqual(frames(), []);
  const pending = save.run(undefined, { signal: controller.signal });
  const [sent] = frames();
  assert.equal(sent.params, undefined);
  controller.abort();
  assert.equal((await pending).error.code, 'E_ABORT');
});

test('invalid run options leave the pending call and its eventual result intact', async () => {
  const view = setup();
  let save;
  describe(() => { save = useAction(view.actions.save); return h('text'); }, view);
  const valid = save.run({ id: 1 });
  const [sent] = frames();
  for (const args of [[{ signal: new AbortController().signal }], [2, { signal: 'bad' }], [2, {}, 3]]) {
    assert.equal((await save.run(...args)).ok, false);
    assert.equal(save.status, 'pending');
    assert.deepEqual(frames(), []);
  }
  reply(sent.id, 'saved');
  assert.deepEqual(await valid, { ok: true, value: 'saved' });
  assert.equal(save.status, 'done');
  assert.equal(save.value, 'saved');
});
