import { test, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { decode } from './support/wire.mjs';
import { h, prepare, commit, reset, useAbortSignal, useLocal, dispatch, takeHandlerFailure } from '../src/internal.js';
import { isLxError } from '../src/runtime/errors.js';

beforeEach(() => { reset(); takeHandlerFailure(); });

const render = view => { prepare(view, { env: {} }); commit(); };

test('useAbortSignal is stable while mounted and aborts with an AbortError on unmount', () => {
  const seen = [];
  let shown = true, pass = 0;
  const Row = ({ pass }) => { seen.push(useAbortSignal()); return h('text', {}, String(pass)); };
  const view = () => h('page', {}, shown ? h(Row, { key: 'row', pass: pass++ }) : null);
  render(view);
  render(view);
  assert.equal(seen.length, 2);
  assert.equal(seen[0], seen[1], 'the same signal across renders');
  assert.equal(seen[0].aborted, false, 'not aborted while mounted');
  const log = [];
  seen[0].addEventListener('abort', () => log.push(seen[0].reason.name));
  shown = false;
  render(view);
  assert.deepEqual(log, ['AbortError']);
  assert.equal(isLxError(seen[0].reason, 'E_ABORT'), true, 'the reason is the E_ABORT every cancel carries');
  shown = true;
  render(view);
  assert.notEqual(seen.at(-1), seen[0], 'a remount gets a fresh signal');
  assert.equal(seen.at(-1).aborted, false);
});

test('AbortSignal.any over useAbortSignal aborts when the component unmounts', () => {
  let shown = true, combined, controller;
  const Table = () => {
    const signal = useAbortSignal();
    controller ??= new AbortController();
    combined ??= AbortSignal.any([signal, controller.signal]);
    return h('text', {}, 'table');
  };
  const view = () => h('page', {}, shown ? h(Table, {}) : null);
  render(view);
  assert.equal(combined.aborted, false);
  shown = false;
  render(view);
  assert.equal(combined.aborted, true);
  assert.equal(combined.reason.name, 'AbortError');
});

test('a late result after unmount lands nowhere, checked or not', async () => {
  let shown = true, settle, seenAborted;
  const Loader = () => {
    const text = useLocal('idle');
    const signal = useAbortSignal();
    return h('button', { 'data-testid': 'load', onClick: async () => {
      await new Promise(resolve => { settle = resolve; });
      seenAborted = signal.aborted;
      text.set('loaded');
    } }, text.value);
  };
  const view = () => h('page', {}, shown ? h(Loader, {}) : null);
  const nodes = decode(prepare(view, { env: {} }));
  commit();
  dispatch(nodes.find(node => node.testId === 'load').props.onClick);
  shown = false;
  render(view);
  settle();
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(seenAborted, true);
  assert.equal(takeHandlerFailure(), '', 'the late set fails nothing');
});

test('useAbortSignal takes no arguments', () => {
  assert.throws(() => prepare(() => { useAbortSignal(1); return h('page', {}); }, { env: {} }), /VIEW_HOOK: useAbortSignal takes no arguments/);
});
