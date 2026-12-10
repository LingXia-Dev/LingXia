// Web Audio for View pages: the standard AudioContext subset a game needs, mixed natively. Nodes
// the mixer lacks are absent, not stubs.
import { AUDIO_NODES } from './audio-nodes.js';
import { inPageTask } from './task.js';
import { EventTarget as TargetClass, Event as EventClass, handlerProperty } from './events.js';

const named = (name, message) => {
  if (typeof globalThis.DOMException === 'function') return new globalThis.DOMException(message, name);
  const error = Error(message);
  error.name = name;
  return error;
};
const host = name => {
  const fn = globalThis[`__lingxiaAudio${name}`];
  if (typeof fn !== 'function') throw named('NotSupportedError', 'Web Audio is not available in this build');
  return fn;
};
const warn = message => globalThis.__lingxiaWarn?.(`VIEW_AUDIO: ${message}`);


const fire = (target, type) => target.dispatchEvent(new EventClass(type));

// ---- AudioParam ----

const NODE = Object.freeze({ gain: 1, stereoPanner: 2, panner: 3, biquad: 4, source: 5, oscillator: 6, compressor: 7 });
const REDUCTION = 255;
const DESTINATION = 0, LISTENER = 1;
const FLT_MAX = 3.4028234663852886e38;
const KEY = Symbol('audio');
const finite = (value, what) => {
  const number = Number(value);
  if (!Number.isFinite(number)) throw TypeError(`${what}: the value is not a finite number`);
  return number;
};
const time = (value, what) => {
  const number = finite(value, what);
  if (number < 0) throw RangeError(`${what}: the time is negative`);
  return number;
};

export class AudioParam {
  constructor(key, context, node, index, defaultValue, minValue, maxValue, automationRate) {
    if (key !== KEY) throw TypeError('Illegal constructor');
    Object.defineProperties(this, {
      [KEY]: { value: { context, node, index } },
      defaultValue: { value: defaultValue, enumerable: true },
      minValue: { value: minValue, enumerable: true },
      maxValue: { value: maxValue, enumerable: true },
    });
    this.automationRate = automationRate;
  }

  get value() {
    const { context, node, index } = this[KEY];
    const value = host('Value')(context[KEY].id, node, index);
    return Number.isNaN(value) ? this.defaultValue : value;
  }
  set value(value) { this.#op(7, 0, finite(value, 'AudioParam.value'), 0); }

  #op(op, when, value, extra) {
    const { context, node, index } = this[KEY];
    const own = context[KEY];
    if (own.closed) return this;
    const error = host('Param')(own.id, node, index, op, when, value, extra);
    if (error) throw named(error.slice(0, error.indexOf(':')), error.slice(error.indexOf(':') + 2));
    return this;
  }

  setValueAtTime(value, startTime) {
    return this.#op(0, time(startTime, 'setValueAtTime'), finite(value, 'setValueAtTime'), 0);
  }
  linearRampToValueAtTime(value, endTime) {
    return this.#op(1, time(endTime, 'linearRampToValueAtTime'), finite(value, 'linearRampToValueAtTime'), 0);
  }
  exponentialRampToValueAtTime(value, endTime) {
    const number = finite(value, 'exponentialRampToValueAtTime');
    if (number === 0) throw RangeError('exponentialRampToValueAtTime: the value is 0');
    return this.#op(2, time(endTime, 'exponentialRampToValueAtTime'), number, 0);
  }
  setTargetAtTime(target, startTime, timeConstant) {
    const constant = finite(timeConstant, 'setTargetAtTime');
    if (constant < 0) throw RangeError('setTargetAtTime: the time constant is negative');
    return this.#op(3, time(startTime, 'setTargetAtTime'), finite(target, 'setTargetAtTime'), constant);
  }
  setValueCurveAtTime(values, startTime, duration) {
    const length = values?.length ?? 0;
    if (length < 2) throw named('InvalidStateError', 'setValueCurveAtTime: the curve needs at least two values');
    const span = finite(duration, 'setValueCurveAtTime');
    if (span <= 0) throw RangeError('setValueCurveAtTime: the duration is not positive');
    const curve = Float32Array.from(values, (v, i) => finite(v, `setValueCurveAtTime: values[${i}]`));
    const { context, node, index } = this[KEY];
    const own = context[KEY];
    if (own.closed) return this;
    const error = host('Curve')(own.id, node, index, time(startTime, 'setValueCurveAtTime'), span, new Uint8Array(curve.buffer));
    if (error) throw named(error.slice(0, error.indexOf(':')), error.slice(error.indexOf(':') + 2));
    return this;
  }
  cancelScheduledValues(cancelTime) { return this.#op(5, time(cancelTime, 'cancelScheduledValues'), 0, 0); }
  cancelAndHoldAtTime(cancelTime) { return this.#op(6, time(cancelTime, 'cancelAndHoldAtTime'), 0, 0); }
}

const param = (context, node, index, value, min = -FLT_MAX, max = FLT_MAX, rate = 'a-rate') =>
  new AudioParam(KEY, context, node, index, value, min, max, rate);

// ---- AudioBuffer ----

const buffers = typeof FinalizationRegistry === 'function'
  ? new FinalizationRegistry(id => { try { host('BufferFree')(id); } catch {} }) : null;

export class AudioBuffer {
  constructor(options) {
    const { length, numberOfChannels = 1, sampleRate } = options ?? {};
    const channels = Number(numberOfChannels) >>> 0, frames = Number(length) >>> 0, rate = Number(sampleRate);
    if (channels < 1 || channels > 2) throw named('NotSupportedError', `AudioBuffer: ${numberOfChannels} channels; View audio buffers hold 1 or 2`);
    if (frames < 1) throw named('NotSupportedError', 'AudioBuffer: the length is 0');
    if (!(rate >= 3000 && rate <= 768000)) throw named('NotSupportedError', `AudioBuffer: sampleRate ${sampleRate} is outside 3000–768000`);
    const id = options?.[KEY] ?? host('Buffer')(channels, frames, rate);
    if (!id) throw named('QuotaExceededError', 'AudioBuffer: the page\'s audio would pass 128 MiB; long or cross-page music plays through lx.audio in Logic');
    Object.defineProperty(this, KEY, { value: { id, channels, frames, rate, arrays: [], dirty: false } });
    buffers?.register(this, id);
  }
  get sampleRate() { return this[KEY].rate; }
  get length() { return this[KEY].frames; }
  get duration() { return this[KEY].frames / this[KEY].rate; }
  get numberOfChannels() { return this[KEY].channels; }

  getChannelData(channel) {
    const own = this[KEY];
    const at = Number(channel) >>> 0;
    if (at >= own.channels) throw named('IndexSizeError', `getChannelData: channel ${channel} of ${own.channels}`);
    // The page may write into the array; a source takes its contents when it acquires the buffer.
    own.dirty = true;
    return own.arrays[at] ??= new Float32Array(host('BufferRead')(own.id, at));
  }
  copyFromChannel(destination, channel, start = 0) {
    const data = this.getChannelData(channel);
    const from = Number(start) >>> 0;
    if (from < data.length) destination.set(data.subarray(from, from + destination.length));
  }
  copyToChannel(source, channel, start = 0) {
    const data = this.getChannelData(channel);
    const from = Number(start) >>> 0;
    if (from < data.length) data.set(source.subarray(0, data.length - from), from);
  }
}

// A source acquires its buffer's contents when it is set or started, as the spec's acquire steps.
function acquire(buffer) {
  const own = buffer[KEY];
  if (!own.dirty) return own.id;
  own.arrays.forEach((array, channel) => {
    if (array) host('BufferWrite')(own.id, channel, new Uint8Array(array.buffer, array.byteOffset, array.byteLength));
  });
  own.dirty = false;
  return own.id;
}

// ---- Nodes ----

const nodes = typeof FinalizationRegistry === 'function'
  ? new FinalizationRegistry(({ own, node }) => { if (!own.closed) try { host('Release')(own.id, node); } catch {} }) : null;
const contexts = new Map();

export class AudioNode extends TargetClass {
  constructor(key, context, kind, inputs, outputs) {
    if (key !== KEY) throw TypeError('Illegal constructor');
    super();
    const own = context[KEY];
    const node = kind === DESTINATION ? DESTINATION : own.closed ? 0 : host('Node')(own.id, kind);
    if (kind !== DESTINATION && !own.closed && !node) throw named('NotSupportedError', 'the context holds too many nodes');
    Object.defineProperties(this, {
      [KEY]: { value: { node, own } },
      context: { value: context, enumerable: true },
      numberOfInputs: { value: inputs, enumerable: true },
      numberOfOutputs: { value: outputs, enumerable: true },
    });
    this.channelCount = 2;
    this.channelCountMode = 'max';
    this.channelInterpretation = 'speakers';
    if (node) {
      own.nodes.set(node, typeof WeakRef === 'function' ? new WeakRef(this) : { deref: () => this });
      nodes?.register(this, { own, node });
    }
  }

  connect(destination, output = 0, input = 0) {
    if (destination instanceof AudioParam) {
      const target = destination[KEY];
      if (target.context !== this.context) throw named('InvalidAccessError', 'connect: the AudioParam belongs to another AudioContext');
      if (target.node === LISTENER) throw named('NotSupportedError', 'connect: the AudioListener\'s params take no input in View audio; automate them');
      if (Number(output) !== 0) throw named('IndexSizeError', 'connect: View audio nodes have one output');
      if (this.numberOfOutputs === 0) throw named('IndexSizeError', 'connect: this node has no output');
      const { own, node } = this[KEY];
      if (!own.closed) host('Connect')(own.id, node, target.node, target.index);
      return undefined;
    }
    if (!(destination instanceof AudioNode)) throw TypeError('connect: the destination is not an AudioNode');
    if (destination.context !== this.context) throw named('InvalidAccessError', 'connect: the destination belongs to another AudioContext');
    if (Number(output) !== 0 || Number(input) !== 0) throw named('IndexSizeError', 'connect: View audio nodes have one input and one output');
    if (this.numberOfOutputs === 0) throw named('IndexSizeError', 'connect: this node has no output');
    const { own, node } = this[KEY];
    if (!own.closed) host('Connect')(own.id, node, destination[KEY].node, -1);
    return destination;
  }

  disconnect(destination) {
    const { own, node } = this[KEY];
    if (own.closed) return;
    if (destination === undefined || typeof destination === 'number') host('Disconnect')(own.id, node, -1, -1);
    else if (destination instanceof AudioNode) host('Disconnect')(own.id, node, destination[KEY].node, -1);
    else if (destination instanceof AudioParam) host('Disconnect')(own.id, node, destination[KEY].node, destination[KEY].index);
    else throw TypeError('disconnect: the destination is not an AudioNode or AudioParam');
  }
}

export class AudioDestinationNode extends AudioNode {
  constructor(key, context) { super(key, context, DESTINATION, 1, 0); }
  get maxChannelCount() { return 2; }
}

export class GainNode extends AudioNode {
  constructor(context, options) {
    super(KEY, contextOf(context), NODE.gain, 1, 1);
    this.gain = param(context, this[KEY].node, 0, 1);
    if (options?.gain !== undefined) this.gain.value = options.gain;
  }
}

export class StereoPannerNode extends AudioNode {
  constructor(context, options) {
    super(KEY, contextOf(context), NODE.stereoPanner, 1, 1);
    this.pan = param(context, this[KEY].node, 0, 0, -1, 1);
    if (options?.pan !== undefined) this.pan.value = options.pan;
  }
}

const DISTANCE = { linear: 0, inverse: 1, exponential: 2 };
const enumSetter = (values, what) => function (value) {
  if (!(value in values)) return;
  this[KEY][what] = value;
};

export class PannerNode extends AudioNode {
  constructor(context, options = {}) {
    super(KEY, contextOf(context), NODE.panner, 1, 1);
    const node = this[KEY].node;
    Object.assign(this[KEY], { panningModel: 'equalpower', distanceModel: 'inverse', refDistance: 1, maxDistance: 10000,
      rolloffFactor: 1, coneInnerAngle: 360, coneOuterAngle: 360, coneOuterGain: 0 });
    ['positionX', 'positionY', 'positionZ', 'orientationX', 'orientationY', 'orientationZ']
      .forEach((name, i) => { this[name] = param(context, node, i, i === 3 ? 1 : 0); if (options[name] !== undefined) this[name].value = options[name]; });
    for (const name of ['panningModel', 'distanceModel', 'refDistance', 'maxDistance', 'rolloffFactor', 'coneInnerAngle', 'coneOuterAngle', 'coneOuterGain']) {
      if (options[name] !== undefined) this[name] = options[name];
    }
    this.#send();
  }
  #send() {
    const own = this[KEY];
    if (own.own.closed) return;
    host('Panner')(own.own.id, own.node, JSON.stringify([DISTANCE[own.distanceModel], own.refDistance, own.maxDistance,
      own.rolloffFactor, own.coneInnerAngle, own.coneOuterAngle, own.coneOuterGain]));
  }
  // HRTF is accepted and mixed equal-power: games ask for it, and it is not worth a log.
  get panningModel() { return this[KEY].panningModel; }
  set panningModel(value) { if (value === 'equalpower' || value === 'HRTF') this[KEY].panningModel = value; }
  get distanceModel() { return this[KEY].distanceModel; }
  set distanceModel(value) { if (value in DISTANCE) { this[KEY].distanceModel = value; this.#send(); } }
  get refDistance() { return this[KEY].refDistance; }
  set refDistance(value) { this.#number('refDistance', value, v => v >= 0); }
  get maxDistance() { return this[KEY].maxDistance; }
  set maxDistance(value) { this.#number('maxDistance', value, v => v > 0); }
  get rolloffFactor() { return this[KEY].rolloffFactor; }
  set rolloffFactor(value) { this.#number('rolloffFactor', value, v => v >= 0); }
  get coneInnerAngle() { return this[KEY].coneInnerAngle; }
  set coneInnerAngle(value) { this.#number('coneInnerAngle', value, () => true); }
  get coneOuterAngle() { return this[KEY].coneOuterAngle; }
  set coneOuterAngle(value) { this.#number('coneOuterAngle', value, () => true); }
  get coneOuterGain() { return this[KEY].coneOuterGain; }
  set coneOuterGain(value) {
    const number = finite(value, 'coneOuterGain');
    if (number < 0 || number > 1) throw named('InvalidStateError', 'coneOuterGain is outside [0, 1]');
    this.#number('coneOuterGain', number, () => true);
  }
  #number(name, value, valid) {
    const number = finite(value, name);
    if (!valid(number)) throw RangeError(`${name}: ${value} is out of range`);
    this[KEY][name] = number;
    this.#send();
  }
  setPosition(x, y, z) {
    const now = this.context.currentTime;
    this.positionX.setValueAtTime(x, now); this.positionY.setValueAtTime(y, now); this.positionZ.setValueAtTime(z, now);
  }
  setOrientation(x, y, z) {
    const now = this.context.currentTime;
    this.orientationX.setValueAtTime(x, now); this.orientationY.setValueAtTime(y, now); this.orientationZ.setValueAtTime(z, now);
  }
}

const FILTER = { lowpass: 0, highpass: 1, bandpass: 2, lowshelf: 3, highshelf: 4, peaking: 5, notch: 6, allpass: 7 };

export class BiquadFilterNode extends AudioNode {
  constructor(context, options = {}) {
    super(KEY, contextOf(context), NODE.biquad, 1, 1);
    const node = this[KEY].node, nyquist = context.sampleRate / 2;
    this.frequency = param(context, node, 0, 350, 0, nyquist);
    this.detune = param(context, node, 1, 0, -153600, 153600);
    this.Q = param(context, node, 2, 1);
    this.gain = param(context, node, 3, 0, -FLT_MAX, 1541);
    this[KEY].type = 'lowpass';
    for (const name of ['frequency', 'detune', 'Q', 'gain']) if (options[name] !== undefined) this[name].value = options[name];
    if (options.type !== undefined) this.type = options.type;
  }
  get type() { return this[KEY].type; }
  set type(value) {
    if (!(value in FILTER)) return;
    this[KEY].type = value;
    const { own, node } = this[KEY];
    if (!own.closed) host('Set')(own.id, node, 4, FILTER[value], 0, 0);
  }
}

const pendingSources = new WeakSet();

export class DynamicsCompressorNode extends AudioNode {
  constructor(context, options = {}) {
    super(KEY, contextOf(context), NODE.compressor, 1, 1);
    const node = this[KEY].node;
    this.threshold = param(context, node, 0, -24, -100, 0, 'k-rate');
    this.knee = param(context, node, 1, 30, 0, 40, 'k-rate');
    this.ratio = param(context, node, 2, 12, 1, 20, 'k-rate');
    this.attack = param(context, node, 3, 0.003, 0, 1, 'k-rate');
    this.release = param(context, node, 4, 0.25, 0, 1, 'k-rate');
    for (const name of ['threshold', 'knee', 'ratio', 'attack', 'release']) if (options[name] !== undefined) this[name].value = options[name];
  }
  /** The gain reduction now, in dB. */
  get reduction() {
    const { own, node } = this[KEY];
    return own.closed ? 0 : host('Value')(own.id, node, REDUCTION);
  }
}

export class AudioScheduledSourceNode extends AudioNode {
  constructor(key, context, kind) {
    super(key, context, kind, 0, 1);
    this[KEY].started = false;
  }
  start(when = 0, offset, duration) {
    const own = this[KEY];
    if (own.started) throw named('InvalidStateError', 'start: a source starts once; make a new one for each play');
    const at = time(when, 'start');
    const from = offset === undefined ? 0 : time(offset, 'start: offset');
    const span = duration === undefined ? -1 : time(duration, 'start: duration');
    own.started = true;
    this.beforeStart?.();
    if (!own.own.closed) host('Start')(own.own.id, own.node, at, from, span);
    pendingSources.add(this);
    // Held until it ends, so a fire-and-forget source plays out.
    own.own.playing.add(this);
  }
  stop(when = 0) {
    const own = this[KEY];
    if (!own.started) throw named('InvalidStateError', 'stop: the source has not started');
    if (!own.own.closed) host('Stop')(own.own.id, own.node, time(when, 'stop'));
  }
}
handlerProperty(AudioScheduledSourceNode, 'ended');

export class AudioBufferSourceNode extends AudioScheduledSourceNode {
  constructor(context, options = {}) {
    super(KEY, contextOf(context), NODE.source);
    const node = this[KEY].node;
    this.playbackRate = param(context, node, 0, 1, -FLT_MAX, FLT_MAX, 'k-rate');
    this.detune = param(context, node, 1, 0, -FLT_MAX, FLT_MAX, 'k-rate');
    Object.assign(this[KEY], { buffer: null, loop: false, loopStart: 0, loopEnd: 0 });
    if (options.buffer !== undefined) this.buffer = options.buffer;
    for (const name of ['loop', 'loopStart', 'loopEnd']) if (options[name] !== undefined) this[name] = options[name];
    for (const name of ['playbackRate', 'detune']) if (options[name] !== undefined) this[name].value = options[name];
  }
  get buffer() { return this[KEY].buffer; }
  set buffer(value) {
    if (value !== null && !(value instanceof AudioBuffer)) throw TypeError('buffer: not an AudioBuffer');
    const own = this[KEY];
    if (own.buffer && value) throw named('InvalidStateError', 'buffer: a source takes one buffer');
    own.buffer = value;
    if (!own.own.closed) host('Set')(own.own.id, own.node, 1, value ? acquire(value) : 0, 0, 0);
  }
  beforeStart() {
    const { buffer, own, node } = this[KEY];
    if (buffer?.[KEY].dirty && !own.closed) host('Set')(own.id, node, 1, acquire(buffer), 0, 0);
  }
  #loop() {
    const { own, node, loop, loopStart, loopEnd } = this[KEY];
    if (!own.closed) host('Set')(own.id, node, 2, loop ? 1 : 0, loopStart, loopEnd);
  }
  get loop() { return this[KEY].loop; }
  set loop(value) { this[KEY].loop = !!value; this.#loop(); }
  get loopStart() { return this[KEY].loopStart; }
  set loopStart(value) { this[KEY].loopStart = finite(value, 'loopStart'); this.#loop(); }
  get loopEnd() { return this[KEY].loopEnd; }
  set loopEnd(value) { this[KEY].loopEnd = finite(value, 'loopEnd'); this.#loop(); }
}

const WAVE = { sine: 0, square: 1, sawtooth: 2, triangle: 3 };

export class OscillatorNode extends AudioScheduledSourceNode {
  constructor(context, options = {}) {
    super(KEY, contextOf(context), NODE.oscillator);
    const node = this[KEY].node, nyquist = context.sampleRate / 2;
    this.frequency = param(context, node, 0, 440, -nyquist, nyquist);
    this.detune = param(context, node, 1, 0, -153600, 153600);
    this[KEY].type = 'sine';
    for (const name of ['frequency', 'detune']) if (options[name] !== undefined) this[name].value = options[name];
    if (options.type !== undefined) this.type = options.type;
  }
  get type() { return this[KEY].type; }
  set type(value) {
    if (value === 'custom') throw named('InvalidStateError', "type: 'custom' needs setPeriodicWave, which View audio lacks");
    if (!(value in WAVE)) return;
    this[KEY].type = value;
    const { own, node } = this[KEY];
    if (!own.closed) host('Set')(own.id, node, 3, WAVE[value], 0, 0);
  }
}

export class AudioListener {
  constructor(key, context) {
    if (key !== KEY) throw TypeError('Illegal constructor');
    ['positionX', 'positionY', 'positionZ', 'forwardX', 'forwardY', 'forwardZ', 'upX', 'upY', 'upZ']
      .forEach((name, i) => Object.defineProperty(this, name, { value: param(context, LISTENER, i, i === 5 ? -1 : i === 7 ? 1 : 0), enumerable: true }));
    Object.defineProperty(this, KEY, { value: context });
  }
  setPosition(x, y, z) {
    const now = this[KEY].currentTime;
    this.positionX.setValueAtTime(x, now); this.positionY.setValueAtTime(y, now); this.positionZ.setValueAtTime(z, now);
  }
  setOrientation(x, y, z, ux, uy, uz) {
    const now = this[KEY].currentTime;
    this.forwardX.setValueAtTime(x, now); this.forwardY.setValueAtTime(y, now); this.forwardZ.setValueAtTime(z, now);
    this.upX.setValueAtTime(ux, now); this.upY.setValueAtTime(uy, now); this.upZ.setValueAtTime(uz, now);
  }
}

function contextOf(context) {
  if (!(context instanceof AudioContext)) throw TypeError('the first argument is not an AudioContext');
  return context;
}

// ---- AudioContext ----

const PENDING_WARN_MS = 2000;

export class AudioContext extends TargetClass {
  constructor(options = {}) {
    // A context belongs to the page whose task makes it; module top level is no page's.
    if (!inPageTask()) {
      warn('an AudioContext was made at module scope, where no page owns it; make it in a handler or effect');
      throw named('InvalidStateError', 'AudioContext: no page task is running; make it in a handler or effect');
    }
    super();
    const hint = options.latencyHint ?? 'interactive';
    const seconds = typeof hint === 'number' ? hint : hint === 'playback' ? 0.1 : hint === 'balanced' ? 0.05 : 0;
    const opened = JSON.parse(host('Open')(seconds));
    if (options.sampleRate !== undefined && Number(options.sampleRate) !== opened.sampleRate) {
      host('State')(opened.id, 3);
      throw named('NotSupportedError', `AudioContext: sampleRate is the device's (${opened.sampleRate}); View audio does not resample the output`);
    }
    const own = { id: opened.id, state: opened.state, closed: false, nodes: new Map(), playing: new Set(), resumes: [], decodes: new Map(), context: this };
    Object.defineProperties(this, {
      [KEY]: { value: own },
      sampleRate: { value: opened.sampleRate, enumerable: true },
      baseLatency: { value: opened.baseLatency, enumerable: true },
    });
    this.outputLatency = opened.outputLatency;
    Object.defineProperties(this, {
      destination: { value: new AudioDestinationNode(KEY, this), enumerable: true },
      listener: { value: new AudioListener(KEY, this), enumerable: true },
    });
    contexts.set(own.id, own);
  }

  get currentTime() { const own = this[KEY]; return own.closed ? own.closedAt ?? 0 : host('Time')(own.id); }
  get state() { return this[KEY].state; }

  resume() {
    const own = this[KEY];
    if (own.closed) return Promise.reject(named('InvalidStateError', 'resume: the AudioContext is closed'));
    const state = host('State')(own.id, 1);
    setState(own, state);
    if (state === 'running') return Promise.resolve();
    // Interrupted or hidden: it settles when the context runs again, not before.
    return new Promise((resolve, reject) => {
      const entry = { resolve, reject, timer: null };
      entry.timer = globalThis.setTimeout?.(() => {
        if (own.resumes.includes(entry)) warn(`resume() has waited ${PENDING_WARN_MS / 1000} s while the context is ${own.state}; it settles when the page shows again or the interruption ends. Don't await it before drawing or input`);
      }, PENDING_WARN_MS);
      own.resumes.push(entry);
    });
  }

  suspend() {
    const own = this[KEY];
    if (own.closed) return Promise.reject(named('InvalidStateError', 'suspend: the AudioContext is closed'));
    setState(own, host('State')(own.id, 2));
    return Promise.resolve();
  }

  close() {
    const own = this[KEY];
    if (own.closed) return Promise.reject(named('InvalidStateError', 'close: the AudioContext is already closed'));
    own.closedAt = this.currentTime;
    host('State')(own.id, 3);
    closed(own);
    return Promise.resolve();
  }

  createBuffer(numberOfChannels, length, sampleRate) { return new AudioBuffer({ numberOfChannels, length, sampleRate }); }

  decodeAudioData(audioData, successCallback, errorCallback) {
    const own = this[KEY];
    const fail = error => { if (typeof errorCallback === 'function') errorCallback(error); return Promise.reject(error); };
    if (!(audioData instanceof ArrayBuffer)) return fail(TypeError('decodeAudioData: the data is not an ArrayBuffer'));
    if (own.closed) return fail(named('InvalidStateError', 'decodeAudioData: the AudioContext is closed'));
    const job = host('Decode')(own.id, new Uint8Array(audioData));
    if (!job) return fail(named('EncodingError', 'decodeAudioData: the data could not be read'));
    return new Promise((resolve, reject) => own.decodes.set(job, { resolve, reject, successCallback, errorCallback }));
  }
}
handlerProperty(AudioContext, 'statechange');

function setState(own, state) {
  if (own.state === state) return;
  own.state = state;
  if (state === 'running') {
    const resumes = own.resumes.splice(0);
    for (const entry of resumes) { globalThis.clearTimeout?.(entry.timer); entry.resolve(); }
  }
  fire(own.context, 'statechange');
  session.recheck();
}

function closed(own) {
  own.closed = true;
  contexts.delete(own.id);
  for (const entry of own.resumes.splice(0)) {
    globalThis.clearTimeout?.(entry.timer);
    entry.reject(named('InvalidStateError', 'resume: the AudioContext closed'));
  }
  for (const [, entry] of own.decodes) entry.reject(named('InvalidStateError', 'decodeAudioData: the AudioContext closed'));
  own.decodes.clear();
  own.playing.clear();
  setState(own, 'closed');
}

// The factories of the nodes the mixer renders, from the table the compiler checks against.
const NODE_CLASSES = { GainNode, StereoPannerNode, PannerNode, BiquadFilterNode, DynamicsCompressorNode, AudioBufferSourceNode, OscillatorNode };
for (const { factory, constructor, mixed } of AUDIO_NODES) {
  if (!mixed) continue;
  const Node = NODE_CLASSES[constructor];
  Object.defineProperty(AudioContext.prototype, factory, { value() { return new Node(this); }, writable: true, configurable: true });
}

/** Native news for the page: state changes, endings and decodes. */
export function audioEvents(list) {
  for (const event of Array.isArray(list) ? list : []) {
    if (event.decoded !== undefined) {
      for (const own of contexts.values()) {
        const entry = own.decodes.get(event.decoded);
        if (!entry) continue;
        own.decodes.delete(event.decoded);
        if (event.error) {
          const colon = event.error.indexOf(':');
          const error = named(event.error.slice(0, colon), event.error.slice(colon + 2));
          if (typeof entry.errorCallback === 'function') entry.errorCallback(error);
          entry.reject(error);
        } else {
          const buffer = new AudioBuffer({ numberOfChannels: event.channels, length: event.length, sampleRate: event.sampleRate, [KEY]: event.buffer });
          if (typeof entry.successCallback === 'function') entry.successCallback(buffer);
          entry.resolve(buffer);
        }
      }
      continue;
    }
    const own = contexts.get(event.context);
    if (!own) continue;
    if (event.state) setState(own, event.state);
    for (const id of event.ended ?? []) {
      const node = own.nodes.get(id)?.deref();
      own.nodes.delete(id);
      if (!node) continue;
      own.playing.delete(node);
      try { host('Release')(own.id, id); } catch {}
      fire(node, 'ended');
    }
  }
  session.recheck();
}

// ---- navigator.audioSession ----

const SESSION_TYPES = ['auto', 'ambient', 'playback'];

/** One for the lxapp. `playback` takes the device's audio and stops others; the rest mix. */
export class AudioSession extends TargetClass {
  constructor(key) {
    if (key !== KEY) throw TypeError('Illegal constructor');
    super();
    Object.defineProperty(this, KEY, { value: { state: null } });
  }
  get type() { try { return host('Session')(0, ''); } catch { return 'auto'; } }
  set type(value) { if (SESSION_TYPES.includes(value)) host('Session')(1, value); }
  get state() { try { return host('Session')(2, ''); } catch { return 'inactive'; } }
  recheck() {
    const own = this[KEY];
    const state = this.state;
    if (own.state !== null && own.state !== state) {
      own.state = state;
      fire(this, 'statechange');
    }
    own.state = state;
  }
}
handlerProperty(AudioSession, 'statechange');

export const session = new AudioSession(KEY);
