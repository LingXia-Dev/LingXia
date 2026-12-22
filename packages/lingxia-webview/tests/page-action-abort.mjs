import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

// Page actions over the shipped bridge: an abort rejects with the signal's
// reason, as in a GPU View, and Logic is told to stop.
const sent = [];
const context = vm.createContext({
  console: { log() {}, warn() {}, error() {}, info() {}, debug() {}, group() {}, groupEnd() {} },
  setTimeout, clearTimeout,
  document: {
    documentElement: { lang: '' }, readyState: 'complete',
    addEventListener() {}, removeEventListener() {}, getElementById() { return null; },
  },
  window: {
    __LX_BRIDGE_CFG: { os: 'windows', nonce: 'abort-test' },
    __LX_RUNTIME_CONFIG: {},
    LingXiaProxy: {
      supportsMessagePort: () => false, getPort: () => '',
      postMessage: (frame) => sent.push(JSON.parse(frame)),
    },
    addEventListener() {}, removeEventListener() {}, setTimeout, clearTimeout,
    scrollX: 0, scrollY: 0,
  },
});
vm.runInContext(readFileSync(new URL('../dist/bridge-runtime.es2020.js', import.meta.url), 'utf8'), context);
vm.runInContext('__LingXiaBridgeBundle', context).initBridge();
const receive = (frame) => context.window.__LingXiaRecvMessage(JSON.stringify({ v: 2, ...frame }));
const requests = (method) => sent.filter((frame) => frame.kind === 'req' && frame.method === method);
const cancels = () => sent.filter((frame) => frame.kind === 'cancel').map((frame) => frame.id);
receive({ kind: 'helloAck', nonce: 'abort-test', protocol: 2, sessionId: 'test-session' });
receive({ kind: 'ready', sessionId: 'test-session' });

globalThis.window = context.window;
window.__pageBridge = { __names: ['save', 'feed'], __modes: { save: 'call', feed: 'stream' } };
const runtime = await import('../dist/test/runtime.mjs');
const actions = runtime.getPageActions();
assert.equal(runtime.isPageReady(), false);
receive({ kind: 'res', id: requests('state.getSnapshot').at(-1).id, ok: true, result: { rev: 1, state: {} } });
await runtime.whenPageReady({ timeoutMs: 100 });

// A unary abort rejects with the very reason given, and Logic hears the cancel.
{
  const controller = new AbortController();
  const reason = { why: 'user left' };
  const call = actions.save({ id: 1 }, { signal: controller.signal });
  await new Promise((resolve) => setTimeout(resolve, 0));
  const request = requests('save').at(-1);
  assert.deepEqual(request.params, { id: 1 });
  controller.abort(reason);
  await assert.rejects(call, (error) => error === reason);
  assert.ok(cancels().includes(request.id), 'Logic is told');
}

// Already aborted: rejects with the reason and sends nothing.
{
  const reason = new Error('never mind');
  const before = sent.length;
  await assert.rejects(actions.save({ id: 2 }, { signal: AbortSignal.abort(reason) }), (error) => error === reason);
  await assert.rejects(actions.feed(undefined, { signal: AbortSignal.abort(reason) }).result, (error) => error === reason);
  assert.equal(sent.length, before, 'nothing reaches the transport');
}

// The old untyped form fails before the signal can disappear during serialization.
assert.throws(() => actions.save({ signal: new AbortController().signal }), /options second/);
for (const signal of [undefined, 'mine']) {
  const call = actions.save({ signal });
  await new Promise(resolve => setTimeout(resolve, 0));
  const request = requests('save').at(-1);
  assert.deepEqual(request.params, signal === undefined ? {} : { signal });
  receive({ kind: 'res', id: request.id, ok: true, result: null });
  await call;
}

// A timeout signal rejects with its own TimeoutError.
{
  const signal = AbortSignal.timeout(10);
  const call = actions.save({ id: 3 }, { signal });
  // Node does not hold the process open for `AbortSignal.timeout`'s timer.
  const alive = setTimeout(() => {}, 1_000);
  await assert.rejects(call, (error) => error === signal.reason && error.name === 'TimeoutError');
  clearTimeout(alive);
  assert.ok(cancels().includes(requests('save').at(-1).id));
}

// A stream keeps its id, items and tap; an abort rejects `result` and the
// iterator with the reason, and Logic hears the cancel.
{
  const controller = new AbortController();
  const reason = { why: 'switched tab' };
  const stream = actions.feed({ q: 'x' }, { signal: controller.signal });
  const request = requests('feed').at(-1);
  assert.equal(stream.id, request.id);
  const tapped = [];
  stream[Symbol.for('lingxia.streamTap')]((item) => tapped.push(item));
  const iterator = stream[Symbol.asyncIterator]();
  const first = iterator.next();
  receive({ kind: 'event', id: request.id, seq: 0, payload: 'a' });
  // The iterator result comes from the bridge's realm: compare its fields.
  const { done, value } = await first;
  assert.deepEqual({ done, value }, { done: false, value: 'a' });
  assert.deepEqual(tapped, ['a']);
  const pending = iterator.next();
  controller.abort(reason);
  await assert.rejects(stream.result, (error) => error === reason);
  await assert.rejects(pending, (error) => error === reason);
  assert.ok(cancels().includes(request.id), 'Logic is told');
}

// Without a signal, cancel() still settles E_ABORT and tells Logic.
{
  const stream = actions.feed({ q: 'y' });
  const request = requests('feed').at(-1);
  stream.cancel();
  receive({ kind: 'res', id: request.id, ok: false, error: { code: 'E_ABORT', message: 'canceled' } });
  await assert.rejects(stream.result, { code: 'E_ABORT' });
  assert.ok(cancels().includes(request.id));
}
console.log('page action abort: ok');
