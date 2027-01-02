import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';

// What the shim alone decides; `websocket.rs` runs it against real servers.
const factory = Function('return ' + readFileSync(new URL('./websocket.js', import.meta.url), 'utf8'))();
const fail = (code, reason) => (detail) => { throw Object.assign(new Error(String(detail)), { code, reason }); };

/** A socket over a transport the test drives; `end` settles it as the native side does. */
async function connect(transport = {}, options = {}) {
  const ended = Promise.withResolvers();
  const calls = [];
  const host = {
    open: (...args) => {
      calls.push(['open', ...args]);
      return {
        closed: ended.promise, ready: '', read: () => ended.promise.then(() => undefined), send: () => true,
        discard: () => calls.push(['discard']),
        close: (code, reason, act) => { if (act) calls.push(['close', code, reason]); },
        abort: () => ended.resolve({ info: { code: 1006, reason: '', wasClean: false }, cause: 'aborted' }),
        ...transport,
      };
    },
    invalid: fail('E_INVALID_ARG'),
    aborted: fail('E_ABORT'),
    lost: (code) => fail('E_NETWORK', code === 1006 ? 'connectionFailed' : 'connectionClosed')(code),
    left: fail('E_INVALID_STATE'),
    taken: fail('E_INVALID_STATE'),
    watch: (callback, _, follow) => follow(callback),
  };
  const socket = await factory(host)('wss://example.test', options);
  const end = (code, wasClean = true) => ended.resolve({ info: { code, reason: '', wasClean }, cause: '' });
  return { socket, calls, end };
}

test('a header without a value is skipped and the defaults reach the transport', async () => {
  const { calls } = await connect({}, { headers: { a: '1', b: undefined, c: null }, signal: null });
  assert.deepEqual(calls[0], ['open', 'wss://example.test', '[["a","1"]]', '[]', 15000, 60000]);
});

test('abort interrupts the handshake, a pending read and a pending send', async () => {
  const controller = new AbortController();
  const ready = Promise.withResolvers();
  const opening = connect({ ready: ready.promise, abort: () => ready.reject(new Error('dropped')) }, { signal: controller.signal });
  controller.abort();
  await assert.rejects(opening, { code: 'E_ABORT' });

  const later = new AbortController();
  const write = Promise.withResolvers();
  const { socket } = await connect({ send: () => write.promise }, { signal: later.signal });
  const pending = [socket.messages[Symbol.asyncIterator]().next(), socket.send('x')];
  later.abort();
  write.resolve(false);
  for (const wait of pending) await assert.rejects(wait, { code: 'E_ABORT' });
  await assert.rejects(socket.send('y'), { code: 'E_ABORT' });
  assert.equal((await socket.closed).code, 1006);
});

test('a loss nobody listens to is no unhandled rejection, and both sides get one error later', async () => {
  const unhandled = [];
  const note = (error) => unhandled.push(error);
  process.on('unhandledRejection', note);
  const { socket, end } = await connect();
  end(1006, false);
  await socket.closed;
  await new Promise((resolve) => setTimeout(resolve, 10));
  process.off('unhandledRejection', note);
  assert.deepEqual(unhandled, []);
  const read = await Array.fromAsync(socket.messages).catch((error) => error);
  const sent = await socket.send('x').catch((error) => error);
  assert.equal(read.reason, 'connectionFailed');
  assert.equal(read, sent);
});

test('close publishes each state once and ends the loop before the peer answers', async () => {
  const left = Promise.withResolvers();
  const { socket, calls, end } = await connect({ read: () => left.promise });
  const states = [];
  const note = (state) => states.push(state);
  socket.state.watch(note);
  const off = socket.state.watch(note);
  off();
  const all = Array.fromAsync(socket.messages);
  socket.close(3001, 'bye');
  socket.close();
  left.resolve(undefined);
  assert.deepEqual(await all, []);
  assert.deepEqual(calls.slice(1), [['close', 3001, 'bye']]);
  await assert.rejects(socket.send('late'), { code: 'E_INVALID_STATE' });
  end(3001);
  await socket.closed;
  // The second watch heard only its first value.
  assert.deepEqual(states, ['open', 'open', 'closing', 'closed']);
});

test('leaving a pending read settles it at once', async () => {
  const left = Promise.withResolvers();
  const { socket, calls } = await connect({ read: () => left.promise, discard: () => left.resolve(undefined) });
  const iterator = socket.messages[Symbol.asyncIterator]();
  const pending = iterator.next();
  await iterator.return();
  assert.deepEqual(await pending, { done: true, value: undefined });
  assert.deepEqual(calls.at(-1), ['close', 1000, '']);
  assert.throws(() => socket.messages[Symbol.asyncIterator](), { code: 'E_INVALID_STATE' });
});

test('a watcher that throws does not keep the others from hearing', async () => {
  const { socket, end } = await connect();
  const states = [];
  socket.state.watch(() => { throw new Error('mine'); });
  socket.state.watch((state) => states.push(state));
  end(1000);
  await socket.closed;
  assert.deepEqual(states, ['open', 'closed']);
});
