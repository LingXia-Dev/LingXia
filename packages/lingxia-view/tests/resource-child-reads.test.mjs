import { test, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { decode } from './support/wire.mjs';
import {
  h, describe, prepare, commit, discard, reset, configureActions, createView,
  useAction, useRead, useChannel, useConfirmLeave, requestLeave,
  takeActionRequests, receiveActionResponse,
} from '../src/internal.js';

beforeEach(() => reset());

const texts = buffer => decode(buffer).filter(node => node.tag === 'text').map(node => node.text);
const frames = () => takeActionRequests().map(JSON.parse);
const flush = async () => { for (let i = 0; i < 6; i++) await Promise.resolve(); };
const setup = () => {
  configureActions({ __names: ['save', 'probe', 'room'], __modes: { save: 'call', probe: 'call', room: 'call' } });
  return createView({}, {});
};
const answer = (id, result) => receiveActionResponse({ v: 2, kind: 'res', id, ok: true, result });
const fail = (id, code, message) => receiveActionResponse({ v: 2, kind: 'res', id, ok: false, error: { code, message } });

test('child reading useAction handle updates across done, failed, and canceled while method-only child is recalled', async () => {
  const view = setup();
  let handle;
  const runs = { Status: 0, Controls: 0 };
  function Status({ action }) {
    runs.Status++;
    return h('text', {}, `${action.status}:${action.pending}:${action.value ?? ''}:${action.error?.code ?? ''}`);
  }
  function Controls({ action }) {
    runs.Controls++;
    return h('button', { onClick: () => action.run('go') }, h('text', {}, 'go'));
  }
  const render = () => {
    handle = useAction(view.actions.save);
    return h('view', {}, h(Status, { action: handle }), h(Controls, { action: handle }));
  };

  assert.deepEqual(texts(describe(render, view)), ['idle:false::', 'go']);
  assert.deepEqual(runs, { Status: 1, Controls: 1 });

  // Success path
  const p1 = handle.run('ok');
  const [f1] = frames();
  assert.deepEqual(texts(describe(render, view)), ['pending:true::', 'go']);
  assert.equal(runs.Controls, 1, 'method-only child stays recalled during pending');
  answer(f1.id, 'saved');
  await p1;
  assert.deepEqual(texts(describe(render, view)), ['done:false:saved:', 'go']);
  assert.equal(runs.Controls, 1, 'method-only child stays recalled after done');

  // Failure path
  const p2 = handle.run('bad');
  const [f2] = frames();
  assert.deepEqual(texts(describe(render, view)), ['pending:true::', 'go']);
  fail(f2.id, 'E_BAD', 'boom');
  await p2;
  assert.deepEqual(texts(describe(render, view)), ['failed:false::E_BAD', 'go']);
  assert.equal(runs.Controls, 1, 'method-only child stays recalled after failure');

  // Cancel path
  const p3 = handle.run('slow');
  frames();
  assert.deepEqual(texts(describe(render, view)), ['pending:true::', 'go']);
  handle.cancel();
  await p3;
  assert.deepEqual(texts(describe(render, view)), ['canceled:false::', 'go']);
  assert.equal(runs.Controls, 1, 'method-only child stays recalled after cancel');
});

test('child reading useRead handle updates across idle, pending, done, and failed while method-only child is recalled', async () => {
  const view = setup();
  let handle;
  const runs = { Display: 0, Reload: 0 };
  function Display({ read }) {
    runs.Display++;
    return h('text', {}, `${read.status}:${read.value ?? ''}:${read.error?.code ?? ''}`);
  }
  function Reload({ read }) {
    runs.Reload++;
    return h('button', { onClick: read.reload }, h('text', {}, 'reload'));
  }
  const render = () => {
    handle = useRead(view.actions.probe);
    return h('view', {}, h(Display, { read: handle }), h(Reload, { read: handle }));
  };

  assert.deepEqual(texts(describe(render, view)), ['idle::', 'reload']);
  const [f1] = frames();
  assert.deepEqual(texts(describe(render, view)), ['pending::', 'reload']);
  answer(f1.id, 'ready');
  await flush();
  assert.deepEqual(texts(describe(render, view)), ['done:ready:', 'reload']);
  assert.equal(runs.Reload, 1, 'reload-only child stays recalled');

  const p = handle.reload();
  const [f2] = frames();
  fail(f2.id, 'E_NET', 'offline');
  await p;
  assert.deepEqual(texts(describe(render, view)), ['failed:ready:E_NET', 'reload']);
  assert.equal(runs.Reload, 1);
});

test('child reading useChannel handle updates on data and session switch while method-only child is recalled', async () => {
  const view = setup();
  let room = 'a';
  const runs = { Feed: 0, Sender: 0 };
  function Feed({ channel }) {
    runs.Feed++;
    return h('text', {}, `${channel.status}:${channel.value ?? ''}`);
  }
  function Sender({ channel }) {
    runs.Sender++;
    return h('button', { onClick: () => channel.send('hi') }, h('text', {}, 'send'));
  }
  const render = () => {
    const channel = useChannel(view.actions.room, { params: { room } });
    return h('view', {}, h(Feed, { channel }), h(Sender, { channel }));
  };

  assert.deepEqual(texts(describe(render, view)), ['closed:', 'send']);
  const [openA] = frames();
  receiveActionResponse({ v: 2, kind: 'ch.ack', id: openA.id, ok: true });
  await flush();
  receiveActionResponse({ v: 2, kind: 'ch.data', id: openA.id, seq: 0, payload: 'msg-a' });
  assert.deepEqual(texts(describe(render, view)), ['connected:msg-a', 'send']);
  assert.equal(runs.Sender, 1);

  // Switch room: even on the render before commit, child must see the fresh session state, not room A's value
  room = 'b';
  const preview = prepare(render, view);
  assert.deepEqual(texts(preview), ['connecting:', 'send']);
  assert.equal(runs.Sender, 1, 'method-only child stays recalled across session switch');
  commit();
  const reqs = frames();
  const openB = reqs.find(r => r.kind === 'ch.open');
  receiveActionResponse({ v: 2, kind: 'ch.ack', id: openB.id, ok: true });
  await flush();
  receiveActionResponse({ v: 2, kind: 'ch.data', id: openB.id, seq: 0, payload: 'msg-b' });
  assert.deepEqual(texts(describe(render, view)), ['connected:msg-b', 'send']);
  assert.equal(runs.Sender, 1);
});

test('child reading useConfirmLeave handle updates when leave is requested and stayed while method-only child is recalled', async () => {
  const view = setup();
  let guard;
  const runs = { Prompt: 0, Actions: 0 };
  function Prompt({ leaveGuard }) {
    runs.Prompt++;
    return h('text', {}, `${leaveGuard.leaving ?? 'none'}`);
  }
  function Actions({ leaveGuard }) {
    runs.Actions++;
    return h('button', { onClick: leaveGuard.stay }, h('text', {}, 'stay'));
  }
  const render = () => {
    guard = useConfirmLeave({ enabled: true });
    return h('view', {}, h(Prompt, { leaveGuard: guard }), h(Actions, { leaveGuard: guard }));
  };

  assert.deepEqual(texts(describe(render, view)), ['none', 'stay']);
  await flush();
  frames();
  requestLeave('back');
  assert.deepEqual(texts(describe(render, view)), ['back', 'stay']);
  assert.equal(runs.Actions, 1, 'method-only child stays recalled when leaving changes');

  guard.stay();
  assert.deepEqual(texts(describe(render, view)), ['none', 'stay']);
  assert.equal(runs.Actions, 1);
});
