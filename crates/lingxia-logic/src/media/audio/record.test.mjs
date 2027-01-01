import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';

const factory = Function('return ' + readFileSync(new URL('./record.js', import.meta.url), 'utf8'))();
const failure = code => Object.assign(new Error(code), {code});
const turn = () => new Promise(resolve => setImmediate(resolve));

/** A capture the test drives: `emit` is one update from native, `fail` its rejection. */
function fixture(rate = 16000) {
  const pcm = Uint8Array.from({length: rate + 2}, (_, i) => i % 251);
  const queue = [], calls = [];
  let waiting;
  const push = event => waiting ? (waiting(event), waiting = undefined) : queue.push(event);
  const source = {
    next: async () => {
      const event = queue.length ? queue.shift() : await new Promise(resolve => { waiting = resolve; });
      if (event instanceof Error) throw event;
      return event;
    },
    read: async (offset, length) => pcm.slice(offset, offset + length).buffer,
    end: cancel => calls.push(cancel ? 'cancel' : 'stop'),
  };
  const record = factory(
    (sampleRate, maxDurationMs, open) => { calls.push({sampleRate, maxDurationMs, open}); return open ? source : undefined; },
    signal => { throw signal?.reason?.name === 'TimeoutError' ? failure('E_TIMEOUT') : failure('E_ABORT'); },
    () => { throw failure('E_INVALID_STATE'); },
    () => { throw failure('E_INVALID_ARG'); },
    (callback, options, follow) => {
      if (typeof callback !== 'function') throw failure('E_INVALID_ARG');
      return options?.signal?.aborted ? () => {} : follow(callback);
    });
  return {record, pcm, calls, emit: push, fail: code => push(failure(code)),
    finish: (bytes = pcm.length, endedBy = 'stop') => push({bytes, path: 'lx://temp/a.wav', endedBy})};
}

async function unhandled(run) {
  const seen = [];
  // The test runner's own listeners would fail the test.
  const runner = process.rawListeners('unhandledRejection');
  process.removeAllListeners('unhandledRejection');
  process.on('unhandledRejection', error => seen.push(error.code));
  try { await run(); await turn(); await turn(); } finally {
    process.removeAllListeners('unhandledRejection');
    for (const listener of runner) process.on('unhandledRejection', listener);
  }
  return seen;
}

test('the handle is there at once, opening, then follows the capture to its end', async () => {
  const {record, calls, emit, finish} = fixture();
  const session = record();
  assert.deepEqual(calls, [{sampleRate: 16000, maxDurationMs: 60000, open: true}]);
  const seen = [];
  session.state.watch(({phase, durationMs, level}) => seen.push([phase, durationMs, level]));
  emit({bytes: 320});
  await turn();
  emit({bytes: 3200, metered: 1600, level: 0.5});
  await turn();
  emit({bytes: 6400});
  await turn();
  session.stop();
  finish(6400);
  const clip = await session.result;
  assert.deepEqual(seen, [['opening', 0, 0], ['recording', 0, 0], ['recording', 50, 0.5], ['ended', 200, 0]]);
  assert.deepEqual(clip, {path: 'lx://temp/a.wav', type: 'audio/wav', size: 6444, durationMs: 200,
    sampleRate: 16000, endedBy: 'stop'});
  assert.equal(calls.at(-1), 'stop');
  session.stop();
  session.cancel();
  assert.equal(calls.length, 2);
  const late = [];
  session.state.watch(value => late.push(value.phase));
  assert.deepEqual(late, ['ended']);
});

for (const sampleRate of [16000, 24000]) {
  test('a late reader gets every sample in 100 ms chunks at ' + sampleRate, async () => {
    const {record, pcm, finish} = fixture(sampleRate);
    const session = record({sampleRate});
    finish();
    assert.equal((await session.result).durationMs, 500);
    const parts = await Array.fromAsync(session.chunks);
    const hundredMs = sampleRate / 10 * 2;
    assert.deepEqual(parts.map(part => part.length), [...Array(5).fill(hundredMs), 2]);
    assert.deepEqual(new Uint8Array(Buffer.concat(parts)), pcm);
    assert.throws(() => session.chunks[Symbol.asyncIterator](), {code: 'E_INVALID_STATE'});
  });
}

test('leaving the chunks loop keeps recording', async () => {
  const {record, emit, finish, pcm, calls} = fixture();
  const session = record();
  emit({bytes: 3200});
  await assert.rejects(async () => {
    for await (const chunk of session.chunks) {
      assert.deepEqual(chunk, pcm.slice(0, 3200));
      throw failure('E_NETWORK');
    }
  }, {code: 'E_NETWORK'});
  assert.equal(calls.length, 1);
  finish();
  assert.equal((await session.result).size, 44 + pcm.length);
});

test('cancel discards at once, whatever native still reports', async () => {
  const {record, emit, finish, calls} = fixture();
  const session = record();
  emit({bytes: 320});
  await turn();
  const read = session.chunks[Symbol.asyncIterator]().next();
  // The capture is over and its clip on the way.
  finish(320);
  session.cancel();
  assert.equal(session.state.get().phase, 'ended');
  assert.equal(calls.at(-1), 'cancel');
  await assert.rejects(read, {code: 'E_ABORT'});
  await assert.rejects(session.result, {code: 'E_ABORT'});
});

test('a signal discards with its own reason, and one already aborted opens nothing', async () => {
  for (const [reason, code] of [[undefined, 'E_ABORT'], [new DOMException('', 'TimeoutError'), 'E_TIMEOUT']]) {
    const {record, calls} = fixture();
    const controller = new AbortController();
    const session = record({signal: controller.signal});
    controller.abort(reason);
    await assert.rejects(session.result, {code});
    assert.equal(calls.at(-1), 'cancel');
    const late = record({signal: controller.signal});
    assert.equal(late.state.get().phase, 'ended');
    await assert.rejects(late.result, {code});
    await assert.rejects(Array.fromAsync(late.chunks), {code});
    assert.equal(calls.at(-1).open, false);
  }
});

test('only an abort nobody handles is silent', async () => {
  const run = end => unhandled(async () => { const f = fixture(); const session = f.record(); end(session, f); });
  assert.deepEqual(await run(session => session.cancel()), []);
  assert.deepEqual(await run((_, {fail}) => fail('E_ABORT')), []);
  assert.deepEqual(await run((_, {fail}) => fail('E_PERMISSION_DENIED')), ['E_PERMISSION_DENIED']);
});

test('a listener that cancels is the last to hear the old state', async () => {
  const {record, emit} = fixture();
  const session = record();
  const seen = [];
  session.state.watch(({phase}) => { if (phase === 'recording') session.cancel(); });
  session.state.watch(({phase}) => seen.push(phase));
  emit({bytes: 320});
  await assert.rejects(session.result, {code: 'E_ABORT'});
  assert.deepEqual(seen, ['opening', 'ended']);
});

test('a failure the loop throws is not an unhandled one too', async () => {
  const seen = await unhandled(async () => {
    const {record, fail} = fixture();
    const reading = Array.fromAsync(record().chunks);
    fail('E_PERMISSION_DENIED');
    await assert.rejects(reading, {code: 'E_PERMISSION_DENIED'});
  });
  assert.deepEqual(seen, []);
});

test('broken options throw at the call', () => {
  const {record, calls} = fixture();
  for (const options of [1, [], {sampleRate: 44100}, {maxDurationMs: 0}, {maxDurationMs: 600001},
    {maxDurationMs: 1.5}, {signal: {}}]) {
    assert.throws(() => record(options), {code: 'E_INVALID_ARG'});
  }
  assert.deepEqual(calls, []);
  const session = record();
  assert.throws(() => session.state.watch(), {code: 'E_INVALID_ARG'});
});
