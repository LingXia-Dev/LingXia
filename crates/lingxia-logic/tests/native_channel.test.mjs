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
  host.pull = pull;
  // As `__LX_CALLBACK__` wraps it: a throw or a rejection is reported and goes no further. An
  // assertion inside a listener would end up here too, so tests record and assert outside.
  const reported = (listener) => (value) => {
    try {
      Promise.resolve(listener(value)).catch((error) => host.failures.push(error.message));
    } catch (error) { host.failures.push(error.message); }
  };
  const channel = (0, eval)(source)((p) => host.sent.push(p), (e) => host.closes.push(e), () => host.pull(), reported, HELD_LIMIT);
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
  const late = [];
  channel.onData((value) => late.push(value));
  await settled();
  assert.deepEqual(late, []);
  assert.throws(() => channel.send(1), { code: 'BRIDGE_STREAM_CLOSED' });
  // The other side ended it: there is nobody to tell.
  assert.deepEqual(host.closes, []);
});

test('a failing listener stops neither the others nor the next message', async () => {
  const { channel, host } = open();
  const seen = [];
  channel.onData(() => { throw new Error('threw'); });
  channel.onData(async () => { throw new Error('rejected'); });
  channel.onData((value) => seen.push(value));
  host.push(data(1), data(2));
  await settled();
  assert.deepEqual(seen, [1, 2]);
  assert.deepEqual(host.failures.sort(), ['rejected', 'rejected', 'threw', 'threw']);
});

test('held messages wait for a listener that stays', async () => {
  const { channel, host } = open();
  host.push(data(1), data(2));
  await settled();
  const left = [];
  channel.onData((value) => left.push(value))();
  await settled();
  assert.deepEqual(left, []);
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
  const seen = [];
  channel.onData((value) => seen.push(value));
  channel.close({ code: 'E_MINE', message: 'done' });
  channel.close();
  host.push(data(2), close());
  await settled();
  assert.deepEqual(seen, []);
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

test('the limit is for messages nobody listens for, not for those a listener is about to get', async () => {
  const { channel, host } = open();
  host.push(...Array.from({ length: HELD_LIMIT }, (_, n) => data(n)));
  await settled();
  const seen = [];
  host.push(data('meanwhile'));
  // Let pull resolve so receive runs before the drain queued by onData.
  await Promise.resolve();
  channel.onData((value) => seen.push(value));
  await settled();
  assert.deepEqual(seen, [0, 1, 2, 3, 'meanwhile']);
});

test('a listener added while held messages are handed over gets the ones after', async () => {
  const { channel, host } = open();
  host.push(data(1), data(2), data(3));
  await settled();
  const inner = [];
  const outer = [];
  channel.onData((value) => {
    outer.push(value);
    if (value === 1) channel.onData((next) => inner.push(next));
  });
  await settled();
  assert.deepEqual([outer, inner], [[1, 2, 3], [2, 3]]);
});

test('a close whose error cannot be sent leaves the channel open', async () => {
  const { channel, host } = open();
  const cycle = {};
  cycle.self = cycle;
  assert.throws(() => channel.close({ code: 'E_MINE', message: 'x', data: cycle }), TypeError);
  assert.deepEqual(host.closes, []);
  const seen = [];
  channel.onData((value) => seen.push(value));
  host.push(data('still open'));
  await settled();
  channel.send('and sends');
  assert.deepEqual([seen, host.sent], [['still open'], ['and sends']]);
  channel.close();
  assert.deepEqual(host.closes, [undefined]);
  assert.deepEqual(await channel.closed, {});
});

test('a read that fails ends the channel on both sides', async () => {
  const { channel, host } = open();
  host.pull = async () => { throw new Error('no more'); };
  host.push(data(1));
  const { error } = await channel.closed;
  assert.equal(error.code, 'E_INTERNAL');
  assert.deepEqual(host.closes.map((wire) => JSON.parse(wire).code), ['E_INTERNAL']);
  assert.throws(() => channel.send(1), { code: 'BRIDGE_STREAM_CLOSED' });
});

test('a signal ends its listener, before or after it is added', async () => {
  const { channel, host } = open();
  const seen = [];
  const left = new AbortController();
  channel.onData((value) => seen.push(['left', value]), { signal: left.signal });
  channel.onData((value) => seen.push(['stays', value]));
  channel.onData((value) => seen.push(['never', value]), { signal: AbortSignal.abort() });
  host.push(data(1));
  await settled();
  left.abort();
  host.push(data(2));
  await settled();
  assert.deepEqual(seen, [['left', 1], ['stays', 1], ['stays', 2]]);
});
