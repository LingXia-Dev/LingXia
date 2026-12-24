// The Logic side of a native channel (`native_channel.js`) over a scripted host.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const source = readFileSync(new URL('../src/native_channel.js', import.meta.url), 'utf8');
globalThis[Symbol.for('lingxia.LxError')] ??= class LxError extends Error {};
const HELD_LIMIT = 4;

function open() {
  const queue = [];
  let wake = null;
  const host = { sent: [], closes: [], failures: [], push(...items) { queue.push(...items); wake?.(); } };
  const pull = async () => {
    while (queue.length === 0) await new Promise((resolve) => { wake = resolve; });
    return queue.shift();
  };
  // As `__LX_CALLBACK__` wraps it: a throw is reported, not rethrown.
  const reported = (listener) => (value) => {
    try { return listener(value); } catch (error) { host.failures.push(error.message); }
  };
  const channel = (0, eval)(source)((p) => host.sent.push(p), (e) => host.closes.push(e), pull, reported, HELD_LIMIT);
  return { channel, host };
}
const data = (value) => ({ kind: 'data', value });
const close = (error) => ({ kind: 'close', error });
const settled = () => new Promise((resolve) => setTimeout(resolve, 5));

test('the first listener also receives what arrived before it, after onData returns', async () => {
  const { channel, host } = open();
  host.push(data(1), data(2));
  await settled();
  const seen = [];
  const off = channel.onData((value) => seen.push([value, typeof off]));
  assert.deepEqual(seen, []);
  host.push(data(3));
  await settled();
  assert.deepEqual(seen, [[1, 'function'], [2, 'function'], [3, 'function']]);
  // Held once: a later listener starts from now.
  const late = [];
  channel.onData((value) => late.push(value));
  host.push(data(4));
  await settled();
  assert.deepEqual(late, [4]);
});

test('messages sent just before the close still arrive', async () => {
  const { channel, host } = open();
  host.push(data('last words'), close({ code: 'E_ABORT', message: 'gone' }));
  const { error } = await channel.closed;
  assert.equal(error.code, 'E_ABORT');
  const seen = [];
  channel.onData((value) => seen.push(value));
  await settled();
  assert.deepEqual(seen, ['last words']);
  // Nothing is left: a listener now is refused, and sending says so.
  channel.onData(() => assert.fail('nothing should arrive'));
  assert.throws(() => channel.send(1), { code: 'BRIDGE_STREAM_CLOSED' });
});

test('a throwing listener stops neither the others nor the next message', async () => {
  const { channel, host } = open();
  const seen = [];
  channel.onData(() => { throw new Error('boom'); });
  channel.onData((value) => seen.push(value));
  host.push(data(1), data(2));
  await settled();
  assert.deepEqual(seen, [1, 2]);
  assert.deepEqual(host.failures, ['boom', 'boom']);
});

test('held messages wait for a listener that stays', async () => {
  const { channel, host } = open();
  host.push(data(1), data(2));
  await settled();
  channel.onData(() => assert.fail('it left before they arrived'))();
  await settled();
  const first = [];
  const off = channel.onData((value) => { first.push(value); off(); });
  await settled();
  const rest = [];
  channel.onData((value) => rest.push(value));
  await settled();
  assert.deepEqual([first, rest], [[1], [2]]);
});

test('nothing arrives after this side closes', async () => {
  const { channel, host } = open();
  host.push(data(1));
  await settled();
  channel.onData(() => assert.fail('closed'));
  channel.close({ code: 'E_MINE', message: 'done' });
  channel.close();
  host.push(data(2), close());
  await settled();
  assert.deepEqual(host.closes.map((wire) => JSON.parse(wire).code), ['E_MINE']);
  assert.equal((await channel.closed).error.code, 'E_MINE');
});

test('a channel nobody listens to holds a bounded number of messages', async () => {
  const { channel, host } = open();
  const warn = console.warn;
  const warnings = [];
  console.warn = (text) => warnings.push(text);
  try {
    host.push(...Array.from({ length: HELD_LIMIT + 3 }, (_, n) => data(n)));
    await settled();
  } finally {
    console.warn = warn;
  }
  const seen = [];
  channel.onData((value) => seen.push(value));
  await settled();
  assert.deepEqual(seen, [0, 1, 2, 3]);
  assert.equal(warnings.length, 1);
});
