import { test, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { AudioContext, AudioBuffer, DynamicsCompressorNode, audioEvents, session } from '../src/runtime/audio.js';
import { setPageTasks } from '../src/runtime/task.js';
import { EventTarget, FallbackEvent, FallbackEventTarget } from '../src/runtime/events.js';

// A host that records calls and answers as the native session does.
let calls, state, opened;
beforeEach(() => {
  calls = [];
  state = 'running';
  opened = [];
  setPageTasks(true);
  let nextNode = 2, nextBuffer = 0, nextJob = 0, nextContext = 0;
  const record = name => (...args) => { calls.push([name, ...args]); return ''; };
  Object.assign(globalThis, {
    __lingxiaAudioOpen: latency => {
      opened.push(latency);
      return JSON.stringify({ id: ++nextContext, sampleRate: 48000, baseLatency: 128 / 48000, outputLatency: 0.02, state });
    },
    __lingxiaAudioNode: (ctx, kind) => { calls.push(['Node', ctx, kind]); return nextNode++; },
    __lingxiaAudioConnect: record('Connect'),
    __lingxiaAudioDisconnect: record('Disconnect'),
    __lingxiaAudioParam: record('Param'),
    __lingxiaAudioCurve: record('Curve'),
    __lingxiaAudioValue: () => 0.5,
    __lingxiaAudioSet: record('Set'),
    __lingxiaAudioPanner: record('Panner'),
    __lingxiaAudioStart: record('Start'),
    __lingxiaAudioStop: record('Stop'),
    __lingxiaAudioRelease: record('Release'),
    __lingxiaAudioTime: () => 1.25,
    __lingxiaAudioState: (ctx, op) => { calls.push(['State', ctx, op]); return op === 3 ? 'closed' : op === 2 ? 'suspended' : state; },
    __lingxiaAudioDecode: () => ++nextJob,
    __lingxiaAudioBuffer: (channels, length) => channels * length > 1e6 ? 0 : ++nextBuffer,
    __lingxiaAudioBufferWrite: (id, channel, bytes) => calls.push(['BufferWrite', id, channel, Array.from(new Float32Array(bytes.buffer, bytes.byteOffset, bytes.byteLength / 4))]),
    __lingxiaAudioBufferRead: (id, channel) => new Float32Array(4).buffer,
    __lingxiaAudioBufferFree: record('BufferFree'),
    __lingxiaAudioSession: (op, value) => op === 0 ? 'auto' : op === 2 ? 'active' : (calls.push(['Session', value]), ''),
  });
});

test('a context is made in a page task; at module scope, with no page task, the constructor throws', () => {
  const warnings = [];
  globalThis.__lingxiaWarn = message => warnings.push(message);
  setPageTasks(false);
  assert.throws(() => new AudioContext(), { name: 'InvalidStateError' });
  assert.match(warnings[0], /^VIEW_AUDIO: .*module scope/);
  assert.deepEqual(opened, [], 'nothing opens on the host');
  setPageTasks(true);
  new AudioContext({ latencyHint: 'playback' });
  assert.deepEqual(opened, [0.1]);
  delete globalThis.__lingxiaWarn;
});

test('the standard shapes: EventTarget, onstatechange, BaseAudioContext members', () => {
  const context = new AudioContext();
  assert.ok(context instanceof EventTarget);
  assert.equal(EventTarget, globalThis.EventTarget, 'the engine\'s own when it has one');
  assert.equal(context.sampleRate, 48000);
  assert.equal(context.currentTime, 1.25);
  assert.equal(context.state, 'running');
  assert.equal(context.onstatechange, null);
  assert.equal(context.destination.maxChannelCount, 2);
  for (const missing of ['createAnalyser', 'createDelay', 'createConvolver', 'audioWorklet', 'createMediaElementSource']) {
    assert.equal(missing in context, false, `${missing} stays absent`);
  }
  assert.throws(() => new AudioContext({ sampleRate: 44100 }), { name: 'NotSupportedError' });
});

test('nodes connect to nodes and params; connect returns the node, or undefined for a param', () => {
  const context = new AudioContext();
  const gain = context.createGain();
  const osc = context.createOscillator();
  const lfo = context.createOscillator();
  assert.equal(osc.connect(gain), gain);
  assert.equal(gain.connect(context.destination), context.destination);
  assert.equal(lfo.connect(osc.frequency), undefined);
  lfo.disconnect(osc.frequency);
  lfo.disconnect();
  assert.deepEqual(calls.filter(c => c[0] === 'Connect' || c[0] === 'Disconnect').map(c => [c[0], ...c.slice(2)]), [
    ['Connect', 3, 2, -1], ['Connect', 2, 0, -1], ['Connect', 4, 3, 0], ['Disconnect', 4, 3, 0], ['Disconnect', 4, -1, -1],
  ]);
  assert.throws(() => gain.connect(new AudioContext().destination), { name: 'InvalidAccessError' });
  assert.throws(() => lfo.connect(new AudioContext().createGain().gain), { name: 'InvalidAccessError' });
  assert.throws(() => lfo.connect(context.listener.positionX), { name: 'NotSupportedError' });
});

test('params schedule natively and throw the spec\'s errors', () => {
  const context = new AudioContext();
  const gain = context.createGain();
  assert.equal(gain.gain.setValueAtTime(0, 0).linearRampToValueAtTime(1, 2), gain.gain);
  assert.throws(() => gain.gain.exponentialRampToValueAtTime(0, 1), RangeError);
  assert.throws(() => gain.gain.setValueAtTime(1, -1), RangeError);
  assert.throws(() => gain.gain.setValueAtTime(NaN, 1), TypeError);
  assert.equal(gain.gain.value, 0.5);
  assert.deepEqual(calls.filter(c => c[0] === 'Param').map(c => c.slice(3, 6)), [[0, 0, 0], [0, 1, 2]]);
});

test('resume() while interrupted stays pending until the context runs', async () => {
  state = 'interrupted';
  const context = new AudioContext();
  assert.equal(context.state, 'interrupted');
  let settled = false;
  const resumed = context.resume().then(() => { settled = true; });
  await Promise.resolve();
  assert.equal(settled, false);
  const seen = [];
  context.onstatechange = () => seen.push(context.state);
  audioEvents([{ context: 1, state: 'running' }]);
  await resumed;
  assert.equal(settled, true);
  assert.deepEqual(seen, ['running']);
});

test('a source starts once and hears onended; ended sources are released', () => {
  const context = new AudioContext();
  const source = context.createBufferSource();
  let ended = 0;
  source.onended = event => { ended++; assert.equal(event.type, 'ended'); };
  source.addEventListener('ended', () => ended++, { once: true });
  source.start(0, 0.5, 1);
  assert.throws(() => source.start(), { name: 'InvalidStateError' });
  assert.deepEqual(calls.find(c => c[0] === 'Start').slice(2), [2, 0, 0.5, 1]);
  audioEvents([{ context: 1, ended: [2] }]);
  assert.equal(ended, 2);
  assert.ok(calls.some(c => c[0] === 'Release' && c[2] === 2));
});

test('writes into getChannelData reach a source when it takes or starts the buffer', () => {
  const context = new AudioContext();
  const buffer = context.createBuffer(1, 4, 48000);
  buffer.getChannelData(0)[1] = 0.25;
  const source = context.createBufferSource();
  source.buffer = buffer;
  assert.deepEqual(calls.find(c => c[0] === 'BufferWrite').slice(1), [1, 0, [0, 0.25, 0, 0]]);
  assert.throws(() => context.createBuffer(3, 4, 48000), { name: 'NotSupportedError' });
  assert.throws(() => new AudioBuffer({ numberOfChannels: 2, length: 1e6, sampleRate: 48000 }), { name: 'QuotaExceededError' });
});

test('decodeAudioData settles on the native answer, naming the formats on failure', async () => {
  const context = new AudioContext();
  const good = context.decodeAudioData(new ArrayBuffer(8));
  const bad = context.decodeAudioData(new ArrayBuffer(8));
  audioEvents([
    { decoded: 1, buffer: 7, channels: 2, length: 480, sampleRate: 48000 },
    { decoded: 2, error: 'EncodingError: AAC is not decoded; View audio reads wav, ogg (Vorbis), mp3 and flac' },
  ]);
  const buffer = await good;
  assert.equal(buffer.duration, 0.01);
  assert.equal(buffer.numberOfChannels, 2);
  await assert.rejects(bad, { name: 'EncodingError', message: /wav, ogg/ });
  await assert.rejects(context.decodeAudioData('nope'), TypeError);
});

test('HRTF is accepted; panner properties reach the mixer', () => {
  const context = new AudioContext();
  const panner = context.createPanner();
  panner.panningModel = 'HRTF';
  assert.equal(panner.panningModel, 'HRTF');
  panner.distanceModel = 'linear';
  panner.maxDistance = 20;
  assert.deepEqual(JSON.parse(calls.filter(c => c[0] === 'Panner').at(-1)[3]), [0, 1, 20, 1, 360, 360, 0]);
  assert.throws(() => panner.refDistance = -1, RangeError);
});

test('close settles pending work and leaves the context closed', async () => {
  state = 'interrupted';
  const context = new AudioContext();
  const resumed = context.resume();
  await context.close();
  assert.equal(context.state, 'closed');
  await assert.rejects(resumed, { name: 'InvalidStateError' });
  await assert.rejects(context.close(), { name: 'InvalidStateError' });
});

test('audioSession: a type for the lxapp, an EventTarget with a state', () => {
  assert.equal(session.type, 'auto');
  session.type = 'playback';
  session.type = 'loud';
  assert.deepEqual(calls.filter(c => c[0] === 'Session'), [['Session', 'playback']]);
  assert.equal(session.state, 'active');
  assert.equal(typeof session.addEventListener, 'function');
});

test('the fallback Event and EventTarget dispatch in order and honour once', () => {
  const target = new FallbackEventTarget();
  const seen = [];
  target.addEventListener('x', () => seen.push('a'), { once: true });
  target.addEventListener('x', { handleEvent: () => seen.push('b') });
  target.dispatchEvent(new FallbackEvent('x'));
  target.dispatchEvent(new FallbackEvent('x'));
  assert.deepEqual(seen, ['a', 'b', 'b']);
});

test('a dynamics compressor takes the spec\'s params and reads its reduction natively', () => {
  const context = new AudioContext();
  const compressor = new DynamicsCompressorNode(context, { threshold: -30, ratio: 4 });
  assert.equal(context.createDynamicsCompressor().constructor, DynamicsCompressorNode);
  assert.deepEqual(['threshold', 'knee', 'ratio', 'attack', 'release'].map(n => [compressor[n].defaultValue, compressor[n].minValue, compressor[n].maxValue, compressor[n].automationRate]), [
    [-24, -100, 0, 'k-rate'], [30, 0, 40, 'k-rate'], [12, 1, 20, 'k-rate'], [0.003, 0, 1, 'k-rate'], [0.25, 0, 1, 'k-rate'],
  ]);
  const [kind] = calls.filter(c => c[0] === 'Node').map(c => c[2]);
  assert.equal(kind, 7);
  assert.deepEqual(calls.filter(c => c[0] === 'Param').map(c => [c[3], c[6]]), [[0, -30], [2, 4]]);
  assert.equal(compressor.reduction, 0.5, 'answered by __lingxiaAudioValue');
});
