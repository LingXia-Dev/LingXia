// `GPUDevice`: one wgpu device of its own per `requestDevice`, owned by the page. A device that
// ends (its own `destroy()`, a loss, the runtime's release) takes its whole object table with it.
import { EventTarget, handlerProperty } from '../events.js';
import { INTERNAL, GPUSupportedFeatures } from './setlike.js';
import { GPUSupportedLimits, GPUAdapterInfo } from './gpu.js';
import { Ids, track } from './ids.js';
import { invalidState, operationError, usv } from './idl.js';
import { inPageTask, scheduler } from '../task.js';
import { endPendingGpuContexts } from '../gpu-canvas.js';
import { Stream } from './encode.js';
import * as ops from './generated/stream.js';
import * as objects from './objects.js';
import { deviceContext, deviceEnded, flush, gpuTaskEnd, pendingStream } from './objects.js';

import { native, words, resetNatives } from './native.js';
const warn = message => globalThis.__lingxiaWarn?.(`VIEW_WEBGPU: ${message}`);

/** Live devices of this page, by native id. */
const live = new Map();
// Bumped per device, so a collected wrapper of an ended device frees nothing.
let generations = 0;

/** What a device keeps besides its wrapper; never references the wrapper. */
export class DeviceState {
  constructor(id, features, limits, info) {
    this.id = id;
    this.generation = ++generations;
    this.dead = false;
    this.features = features;
    this.limits = limits;
    this.info = info;
    this.ids = new Ids();
    this.lost = new Promise(resolve => { this.resolveLost = resolve; });
    this.stream = new Stream(() => pendingStream(this), (which, bytes) => native('Shared')?.(id, which, bytes));
    this.ctx = deviceContext(this);
    this.onFlushAnswer = () => pollLost();
    /** Requests native settles later, by id. */
    this.requests = new Map();
    this.nextRequest = 1;
    /** The filters of the scopes pushed and not popped. */
    this.scopes = [];
    /** Buffers mapped now: a destroyed device unmaps them. */
    this.mapped = new Set();
    /** The bench's counters (`raw.count`), or null. */
    this.counters = null;
    /** The wrapper, weakly: `uncapturederror` is dispatched on it. */
    this.device = null;
  }
  /** A wrapper was collected: its id is dropped in stream order, then reused. */
  collected(id) {
    if (this.dead) return;
    ops.drop(this.stream, id);
    this.ids.release(id);
  }
}

export { gpuTaskEnd };


export class GPUDeviceLostInfo {
  #reason; #message;
  constructor(token, reason, message) {
    if (token !== INTERNAL) throw TypeError('Illegal constructor');
    this.#reason = reason; this.#message = message;
  }
  get reason() { return this.#reason; }
  get message() { return this.#message; }
}

// Symbol slots, not #private: esbuild lowers #private to WeakMap helpers at our ES2020 target.
const STATE = Symbol('state'), FEATURES = Symbol('features'), LIMITS = Symbol('limits');
const INFO = Symbol('info'), QUEUE = Symbol('queue'), LABEL = Symbol('label');

export class GPUQueue {
  constructor(token, state, label) {
    if (token !== INTERNAL) throw TypeError('Illegal constructor');
    this[STATE] = state;
    this[LABEL] = label;
  }
  get label() { return this[LABEL]; }
  set label(value) { this[LABEL] = usv(value, 'label'); }
  submit(commandBuffers) { objects.submit(this[STATE], commandBuffers); }
  writeBuffer(buffer, bufferOffset, data, dataOffset, size) { objects.writeBuffer(this[STATE], buffer, bufferOffset, data, dataOffset, size); }
  writeTexture(destination, data, dataLayout, size) { objects.writeTexture(this[STATE], destination, data, dataLayout, size); }
  copyExternalImageToTexture(source, destination, copySize) { objects.copyExternalImageToTexture(this[STATE], source, destination, copySize); }
  onSubmittedWorkDone() { return objects.onSubmittedWorkDone(this[STATE]); }
}

const states = new WeakMap();
/** The native side of `device`, for the binding's own modules. */
export const stateOf = device => states.get(device);

export class GPUDevice extends EventTarget {
  constructor(token, state, label, queueLabel) {
    if (token !== INTERNAL) throw TypeError('Illegal constructor');
    super();
    this[STATE] = state;
    states.set(this, state);
    this[FEATURES] = new GPUSupportedFeatures(INTERNAL, state.features);
    this[LIMITS] = new GPUSupportedLimits(INTERNAL, state.limits);
    this[INFO] = new GPUAdapterInfo(INTERNAL, state.info);
    this[QUEUE] = new GPUQueue(INTERNAL, state, queueLabel);
    this[LABEL] = label;
  }
  get label() { return this[LABEL]; }
  set label(value) { this[LABEL] = usv(value, 'label'); }
  get features() { return this[FEATURES]; }
  get limits() { return this[LIMITS]; }
  get adapterInfo() { return this[INFO]; }
  get queue() { return this[QUEUE]; }
  get lost() { return this[STATE].lost; }
  createBuffer(descriptor) { return objects.createBuffer(this[STATE], descriptor); }
  createTexture(descriptor) { return objects.createTexture(this[STATE], descriptor); }
  createSampler(descriptor) { return objects.createSampler(this[STATE], descriptor); }
  createBindGroupLayout(descriptor) { return objects.createBindGroupLayout(this[STATE], descriptor); }
  createPipelineLayout(descriptor) { return objects.createPipelineLayout(this[STATE], descriptor); }
  createBindGroup(descriptor) { return objects.createBindGroup(this[STATE], descriptor); }
  createShaderModule(descriptor) { return objects.createShaderModule(this[STATE], descriptor); }
  createComputePipeline(descriptor) { return objects.createComputePipeline(this[STATE], descriptor); }
  createRenderPipeline(descriptor) { return objects.createRenderPipeline(this[STATE], descriptor); }
  createComputePipelineAsync(descriptor) { return objects.createPipelineAsync(this[STATE], descriptor, false); }
  createRenderPipelineAsync(descriptor) { return objects.createPipelineAsync(this[STATE], descriptor, true); }
  createCommandEncoder(descriptor) { return objects.createCommandEncoder(this[STATE], descriptor); }
  createRenderBundleEncoder(descriptor) { return objects.createRenderBundleEncoder(this[STATE], descriptor); }
  createQuerySet(descriptor) { return objects.createQuerySet(this[STATE], descriptor); }
  pushErrorScope(filter) { objects.pushErrorScope(this[STATE], filter); }
  popErrorScope() { return objects.popErrorScope(this[STATE]); }
  /** Valid any number of times; resolves `lost` with `'destroyed'`. */
  destroy() { end(this[STATE], 'destroyed', 'the device was destroyed'); }
}
handlerProperty(GPUDevice, 'uncapturederror');

/** Ends `state`'s device natively and resolves its `lost`. A loss also ends the page's pending contexts. */
function end(state, reason, message, collected = false) {
  if (state.dead) return false;
  // Work the page queued before destroy() still runs.
  if (reason === 'destroyed' && !collected) objects.flush(state);
  state.dead = true;
  live.delete(state.id);
  state.stream.clear();
  deviceEnded(state);
  native('Destroy')?.(state.id, reason !== 'destroyed' && !collected);
  state.resolveLost(new GPUDeviceLostInfo(INTERNAL, reason, message));
  // A lost page device ends every pending onContext of its page (contract §3c.5).
  if (reason !== 'destroyed' && !collected) endPendingGpuContexts(`its device was lost: ${message}`);
  return true;
}

/** Devices the native side lost on its own (a driver loss), heard at the next call that crosses. */
export function pollLost() {
  // The shared word says whether any device has news: no call when none has.
  const shared = words();
  if (shared && shared[1] === 0) return;
  const answer = native('TakeLost')?.();
  if (!answer) return;
  for (const [id, message] of JSON.parse(answer)) {
    const state = live.get(id);
    if (state) end(state, 'unknown', message);
  }
}

/**
 * Opens a device: the native call runs now and throws when refused; the device resolves as the
 * page's next task. With no current page it rejects (contract §3e).
 */
export function openDevice({ features, limits, label, queueLabel }) {
  if (!inPageTask()) {
    warn('requestDevice() ran with no current page (module top level, or a callback no page owns): request the device in onContext or a handler');
    throw invalidState('requestDevice() needs a current page: request the device in onContext or a handler');
  }
  pollLost();
  const answer = JSON.parse(native('RequestDevice')(JSON.stringify({ features, limits: Object.fromEntries(limits) })));
  if (answer.error) {
    if (answer.warn) warn(answer.message);
    throw answer.error === 'TypeError' ? TypeError(answer.message) : operationError(answer.message);
  }
  const state = new DeviceState(answer.device, answer.features, answer.limits, answer.info);
  live.set(state.id, state);
  const device = new GPUDevice(INTERNAL, state, usv(label, 'label'), queueLabel);
  state.device = typeof WeakRef === 'function' ? new WeakRef(device) : device;
  // A collected device wrapper ends its device: nothing can reach it any more.
  track(device, { collected: () => end(state, 'unknown', 'the GPUDevice was collected', true) }, state.id);
  return scheduler.yield().then(() => device);
}

/** Every live device of the page is lost (`lxdev page lose-device`, the runtime's release): how many. */
export function loseGpuDevices(message) {
  let count = 0;
  for (const state of [...live.values()]) if (end(state, 'unknown', message)) count++;
  return count;
}

/** `device` is lost as `loseGpuDevices` loses each: whether it was live. */
export function loseGpuDevice(device, message) {
  const state = stateOf(device);
  return !!state && end(state, 'unknown', message);
}

/** The page reset: its devices end without a loss to report. */
export function resetGpuDevices() {
  for (const state of [...live.values()]) end(state, 'destroyed', 'the page was reset', true);
  resetNatives();
  objects.resetPolling();
}

export const liveDevices = () => live.size;
