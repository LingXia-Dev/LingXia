import { test, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
// The runtime's own pair: Node has a native one, which the View installs nothing over.
import { AbortController, AbortSignal } from '../src/runtime/abort.js';
import { h, prepare, commit, reset, runTimers, takeHandlerFailure } from '../src/internal.js';

beforeEach(() => { reset(); takeHandlerFailure(); });

test('a native pair is never shadowed', () => {
  assert.notEqual(globalThis.AbortController, AbortController);
  assert.equal(typeof globalThis.AbortSignal.any, 'function');
});

test('abort sets aborted and reason before listeners run, once, in registration order', () => {
  const controller = new AbortController();
  const { signal } = controller;
  assert.equal(signal.aborted, false);
  assert.equal(signal.reason, undefined);
  assert.equal(controller.signal, signal, 'one signal per controller');
  assert.equal(Object.prototype.toString.call(signal), '[object AbortSignal]');
  assert.throws(() => new AbortSignal(), TypeError);
  const log = [];
  const second = () => log.push('second');
  signal.addEventListener('abort', function (event) {
    log.push(['first', this === signal, event.type, event.target === signal, signal.aborted, signal.reason]);
  });
  signal.onabort = () => log.push('onabort');
  signal.addEventListener('abort', second);
  signal.addEventListener('abort', second);
  signal.addEventListener('abort', { handleEvent: () => log.push('object') });
  signal.addEventListener('other', () => log.push('other'));
  controller.abort('why');
  controller.abort('again');
  assert.deepEqual(log, [['first', true, 'abort', true, true, 'why'], 'onabort', 'second', 'object']);
  assert.equal(signal.reason, 'why');
  assert.throws(() => signal.throwIfAborted(), error => error === 'why');
});

test('the default reason is an AbortError, and listeners can be removed', () => {
  const controller = new AbortController();
  const log = [];
  const gone = () => log.push('gone');
  controller.signal.addEventListener('abort', gone);
  controller.signal.removeEventListener('abort', gone);
  controller.signal.onabort = () => log.push('handler');
  controller.signal.onabort = null;
  const stop = new AbortController();
  controller.signal.addEventListener('abort', () => log.push('stopped'), { signal: stop.signal });
  stop.abort();
  let calls = 0;
  controller.signal.addEventListener('abort', () => calls++, { once: true });
  controller.abort();
  assert.deepEqual(log, []);
  assert.equal(calls, 1);
  assert.equal(controller.signal.reason.name, 'AbortError');
  assert.ok(controller.signal.reason instanceof Error);
});

test('a throwing listener fails like a handler and the rest still run', () => {
  const controller = new AbortController();
  const log = [];
  controller.signal.addEventListener('abort', () => { throw Error('boom'); });
  controller.signal.addEventListener('abort', () => log.push('after'));
  controller.abort();
  assert.deepEqual(log, ['after']);
  assert.match(takeHandlerFailure() ?? '', /an abort listener threw: boom/);
});

test('AbortSignal.abort is aborted already and fires nothing', () => {
  const signal = AbortSignal.abort();
  assert.equal(signal.aborted, true);
  assert.equal(signal.reason.name, 'AbortError');
  assert.equal(AbortSignal.abort(7).reason, 7);
});

test('AbortSignal.timeout aborts with a TimeoutError on the View clock', () => {
  const signal = AbortSignal.timeout(500);
  const log = [];
  signal.onabort = () => log.push(signal.reason.name);
  assert.equal(runTimers(499), 0);
  assert.equal(signal.aborted, false);
  assert.equal(runTimers(500), 1);
  assert.deepEqual(log, ['TimeoutError']);
  assert.throws(() => AbortSignal.timeout(-1), TypeError);
});

test('AbortSignal.any follows the first source, all dependents read aborted before any event', () => {
  const a = new AbortController(), b = new AbortController();
  const any = AbortSignal.any([a.signal, b.signal]);
  const nested = AbortSignal.any([any]);
  const log = [];
  any.onabort = () => log.push(['any', any.reason, nested.aborted]);
  nested.onabort = () => log.push(['nested', nested.reason]);
  b.abort('b went');
  assert.deepEqual(log, [['any', 'b went', true], ['nested', 'b went']]);
  a.abort('late');
  assert.equal(any.reason, 'b went', 'the first reason stays');
  assert.equal(AbortSignal.any([AbortSignal.abort('now')]).reason, 'now');
  assert.equal(AbortSignal.any([]).aborted, false);
  assert.throws(() => AbortSignal.any([{}]), TypeError);
});

test('page code finds the pair as globals on an engine without one', async () => {
  const saved = [globalThis.AbortController, globalThis.AbortSignal];
  delete globalThis.AbortController; delete globalThis.AbortSignal;
  try {
    const fresh = await import(`../src/runtime/abort.js?bare=${Date.now()}`);
    assert.equal(globalThis.AbortController, fresh.AbortController);
    assert.equal(globalThis.AbortSignal, fresh.AbortSignal);
    assert.equal(Object.keys(globalThis).includes('AbortController'), false, 'not enumerable, as a built-in');
  } finally {
    [globalThis.AbortController, globalThis.AbortSignal] = saved;
  }
});

test('page code that renders still runs with the pair in place', () => {
  prepare(() => { new globalThis.AbortController(); return h('page', {}); }, { env: {} });
  commit();
});
