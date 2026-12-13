// One params rule for a direct call, useRead and useChannel: moving a query between them keeps what it sends.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, describe, reset, configureActions, createView, useRead, useChannel, takeActionRequests, receiveActionResponse } from '../src/internal.js';

const frames = () => takeActionRequests().map(JSON.parse);
const flush = async () => { await Promise.resolve(); await Promise.resolve(); };
const setup = () => { reset(); configureActions({ __names: ['search', 'room'], __modes: { search: 'call', room: 'call' } }); return createView({}, {}); };
const sent = frame => (Object.hasOwn(frame, 'params') ? frame.params : 'omitted');

const cases = [
  [{ q: undefined }, {}],
  [{ q: null }, { q: null }],
  [{ filter: { since: undefined, tags: ['a', undefined] } }, { filter: { tags: ['a', null] } }],
  [null, null],
  [undefined, 'omitted'],
];

test('a direct call, useRead and useChannel send the same params', async () => {
  for (const [input, expected] of cases) {
    const view = setup();
    view.actions.search(input).catch(() => {});
    assert.deepEqual(sent(frames()[0]), expected, `call ${JSON.stringify(input)}`);
    describe(() => { useRead(view.actions.search, { params: input }); return h('text'); }, view);
    assert.deepEqual(sent(frames()[0]), expected, `useRead ${JSON.stringify(input)}`);
    describe(() => { useChannel(view.actions.room, { params: input }); return h('text'); }, view);
    const open = frames().find(frame => frame.kind === 'ch.open');
    assert.deepEqual(open.params === undefined ? 'omitted' : open.params, expected, `useChannel ${JSON.stringify(input)}`);
  }
});

test('a field left undefined is the same params: no second read, no reconnect', async () => {
  const view = setup(); let params = {};
  describe(() => { useRead(view.actions.search, { params }); useChannel(view.actions.room, { params }); return h('text'); }, view);
  const opened = frames(); assert.equal(opened.length, 2);
  receiveActionResponse({ v: 2, kind: 'res', id: opened[0].id, ok: true, result: 1 }); await flush();
  params = { q: undefined };
  describe(() => { useRead(view.actions.search, { params }); useChannel(view.actions.room, { params }); return h('text'); }, view);
  assert.deepEqual(frames(), []);
});

test('params that are not JSON name the action and the field, on every path', () => {
  const view = setup();
  const bad = { filter: { since: new Date(0) } };
  const message = /search payload field filter\.since is not JSON \(Date\)/;
  assert.throws(() => view.actions.search(bad), message);
  assert.throws(() => describe(() => { useRead(view.actions.search, { params: bad }); return h('text'); }, view),
    { message: /^VIEW_READ: search payload field filter\.since is not JSON \(Date\)/ });
  assert.throws(() => describe(() => { useChannel(view.actions.room, { params: { at: new Date(0) } }); return h('text'); }, view),
    { message: /^VIEW_CHANNEL: room payload field at is not JSON \(Date\)/ });
  const loop = { a: {} }; loop.a.back = loop;
  assert.throws(() => describe(() => { useRead(view.actions.search, { params: loop }); return h('text'); }, view), /refers back to/);
  assert.throws(() => describe(() => { useRead(view.actions.search, { params: { s: 'x'.repeat(70000) } }); return h('text'); }, view), /VIEW_LIMIT/);
});
