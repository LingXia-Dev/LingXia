// The `GPU*` object classes. Every object is an id in its device's table and a command in its
// device's stream; the wrapper converts its arguments as WebIDL does, makes the synchronous
// checks the spec throws for (the table in sync-errors.js), and encodes, nothing more.
import * as ops from './generated/stream.js';
import { KIND } from './generated/stream.js';
import { FOREIGN } from './encode.js';
import { INTERNAL } from './setlike.js';
import { track } from './ids.js';
import { abortError, dictionary, enumValue, invalidState, operationError, promising, rangeError, required, sequence, string, typeError, u32, u64, usv } from './idl.js';
import { GPUCompilationInfo, GPUPipelineError, GPUUncapturedErrorEvent, gpuError } from './errors.js';

import { native, words, newsBit, PENDING } from './native.js';
import { hostWait } from '../host-wait.js';
import { ImageBitmap, bitmapId, pixelsBitmap } from '../image-bitmap.js';
import { ImageData } from '../canvas.js';
import { OffscreenCanvas, canvasContextOf } from '../gpu-canvas.js';
import { OffscreenCanvasRenderingContext2D, bitmapIdOf2D } from '../offscreen-canvas-2d.js';
import { DOMException } from '../events.js';
const warn = message => globalThis.__lingxiaWarn?.(`VIEW_WEBGPU: ${message}`);
const EMPTY = Object.freeze([]);
// Held, since interpreted JavaScriptCore looks a function's own property up uncached on every read.
const isView = ArrayBuffer.isView;
// Reused for setBindGroup's Uint32Array form, so its offsets cost no array of their own.
const scratch = [];

// One symbol slot holding a fixed-shape record, not #private (esbuild lowers that to WeakMaps at
// our ES2020 target): interpreted JavaScriptCore reads a symbol key uncached, a record field cached.
const SLOT = Symbol('webgpu');
class Slot {
  constructor(state, kind, id, label) { this.state = state; this.kind = kind; this.id = id; this.label = label; }
}

/** What every WebGPU object is: an id of a kind on one device, and a label. */
export class GPUObjectBase {
  constructor(token, state, kind, id, label) {
    if (token !== INTERNAL) throw TypeError('Illegal constructor');
    this[SLOT] = new Slot(state, kind, id, label);
  }
  get label() { return this[SLOT].label; }
  set label(value) { this[SLOT].label = usv(value, 'label'); }

  /** An argument's id: a TypeError for anything but an object of the kinds in `mask`. */
  static ref(o, mask, nullable, state, what) {
    if (o === null || o === undefined) {
      if (nullable) return 0;
      throw typeError(`${what}: a GPU object is required`);
    }
    const slot = typeof o === 'object' ? o[SLOT] : undefined;
    if (slot == null) throw typeError(`${what}: not a WebGPU object`);
    if (((1 << slot.kind) & mask) === 0) throw typeError(`${what}: a ${o.constructor.name} is the wrong kind of object here`);
    // An object of another device crosses as one native reports a validation error for.
    return slot.state === state ? slot.id : FOREIGN;
  }
  static isObject(o) { return o !== null && typeof o === 'object' && o[SLOT] != null; }
  static idOf(o) { return o[SLOT].id; }
  static stateOf(o) { return o[SLOT].state; }
  /** A consumed encoder or command buffer: its id went back, and any later use is invalid. */
  static retire(o) {
    const slot = o[SLOT], id = slot.id;
    if (id === FOREIGN) return;
    slot.id = FOREIGN;
    slot.state.ids.release(id);
  }
}
const { ref, isObject, idOf, stateOf, retire } = GPUObjectBase;

/** The context a device's walker resolves objects with. */
export function deviceContext(state) {
  return {
    resolve: (o, mask, nullable, what) => ref(o, mask, nullable, state, what),
    isObject,
  };
}

// --- Streams, flushes and what comes back -----------------------------------------------------

// Streams holding commands this task: each crosses when the task ends, if nothing flushed it first.
const pending = new Set();
// Devices whose requests still wait on native (maps, work done, scopes): polled while any do.
const awaiting = new Set();
let pollTimer = null;

/** A stream took its first command since it last crossed. */
export function pendingStream(state) {
  if (!pending.size) {
    // The task's end sends it: told through the shared word, or a call where there is none.
    const shared = words();
    if (shared) shared[0] |= PENDING; else native('Pending')?.();
  }
  pending.add(state);
}

// Run after the task's streams crossed: canvases present the textures the task drew.
const taskEnders = [];
export const onTaskEnd = run => { taskEnders.push(run); };

/** Native, at the end of a page task that encoded: every stream it filled crosses. */
export function gpuTaskEnd() {
  for (const state of pending) flush(state);
  pending.clear();
  for (const run of taskEnders) run();
}

/** Sends the device's stream to native, if it holds anything, and takes what came back. */
export function flush(state) {
  pending.delete(state);
  const s = state.stream;
  if (s.length === 0) { state.ids.commit(); return; }
  // The bench's counters, when on: what crossed, and how long the crossing and decode took.
  const counting = state.counters, t0 = counting ? performance.now() : 0;
  // Shared memory crosses as two lengths: native reads words and arena where they are.
  const answer = state.dead ? 0 : s.shared ? native('FlushShared')(state.id, s.length * 4, s.arenaLength)
    : native('Flush')?.(state.id, s.wordBytes, s.length * 4, s.arena, s.arenaLength) ?? 0;
  if (counting) {
    counting.crossMs += performance.now() - t0;
    counting.flushes++;
    counting.words += s.length;
    counting.decodeMs += (native('DecodeNanos')?.() ?? 0) / 1e6;
    counting.commands += native('LastCommands')?.() ?? 0;
    counting.flushMs += performance.now() - t0;
  }
  s.clear();
  state.ids.commit();
  if (answer === 0) return;
  state.onFlushAnswer?.();
  // What native settled reaches the page at the next poll, a later task as the spec queues it:
  // a request never resolves inside the task that asked.
  if (!state.dead) { awaiting.add(state); schedulePoll(state); }
}

/** Takes and delivers what native settled for `state`: requests, uncaptured errors, a loss. */
function news(state) {
  deliver(state);
  // Polling goes on only while a request waits.
  if (!state.requests.size) awaiting.delete(state);
}

function deliver(state) {
  state.onFlushAnswer?.();
  if (state.dead) return;
  // The shared word says whether this device has anything: no call when it has not.
  const shared = words();
  if (shared && !(shared[1] & newsBit(state.id))) return;
  const answer = native('Take')?.(state.id);
  if (!answer) return;
  const { done, errors } = JSON.parse(answer);
  for (const item of done) settle(state, item);
  for (const error of errors) uncaptured(state, error);
}

function settle(state, item) {
  const waiter = state.requests.get(item.request);
  if (!waiter) return;
  state.requests.delete(item.request);
  if (!state.requests.size) awaiting.delete(state);
  waiter(item);
}

/** A request whose answer native settles later: its id and the promise of the answer. */
function request(state) {
  const id = state.nextRequest++;
  const answer = new Promise(resolve => state.requests.set(id, resolve));
  awaiting.add(state);
  schedulePoll(state);
  return { id, answer };
}

// Native polls every device; the shared word then names those with news.
function pollDevices() {
  native('Poll')?.();
}

function schedulePoll(state) {
  // A View isolate: native waits on the device's work on a thread and wakes the page.
  const watch = native('Watch');
  if (watch) { watch(state.id); return; }
  if (pollTimer !== null) return;
  // Elsewhere the page polls on a runtime wait.
  pollTimer = true;
  hostWait(4, 'a WebGPU request', () => {
    pollTimer = null;
    if (!awaiting.size) return;
    pollDevices();
    for (const state of [...awaiting]) if (!state.dead) news(state);
    if (awaiting.size) schedulePoll([...awaiting][0]);
  });
}

/** Native, as a task of the page: device `id`'s work is done. One that still waits asks again. */
export function gpuWake(id) {
  pollNow();
  for (const state of awaiting) if (state.id === id) native('Watch')?.(id);
}

/** The page's timers were reset: the next request schedules a poll afresh. */
export function resetPolling() { pollTimer = null; }

/** One poll now, as the timer does: tests and the hook drive it. */
export function pollNow() {
  pollDevices();
  for (const state of [...awaiting]) if (!state.dead) news(state);
}

let reported = 0;
function uncaptured(state, error) {
  const object = gpuError(error);
  const device = state.device?.deref?.() ?? state.device;
  // Development: the first errors also reach the log, so an unhandled one is never silent.
  if (reported < 32) { reported++; warn(`uncaptured ${error.kind} error: ${error.message}`); }
  device?.dispatchEvent?.(new GPUUncapturedErrorEvent('uncapturederror', { error: object, cancelable: true }));
}

/** The device ended: what waits on native settles as the spec says for a lost device. */
export function deviceEnded(state) {
  awaiting.delete(state);
  pending.delete(state);
  const waiters = [...state.requests.values()];
  state.requests.clear();
  for (const waiter of waiters) waiter({ lost: true });
  for (const buffer of [...state.mapped]) buffer.unmap();
}

// --- Objects ----------------------------------------------------------------------------------

/** A durable object: its id is freed, through the stream, once the wrapper is collected. */
function made(Class, state, kind, id, label, ...extra) {
  const object = new Class(INTERNAL, state, kind, id, label, ...extra);
  track(object, state, id);
  return object;
}

/** Allocates an id, encodes the create with it, and gives the id back if the encode throws. */
function create(state, encode) {
  const id = state.ids.alloc();
  try {
    encode(id);
  } catch (error) {
    state.ids.release(id);
    throw error;
  }
  return id;
}

function kindClass(name) {
  const Class = class extends GPUObjectBase {};
  Object.defineProperty(Class, 'name', { value: name });
  return Class;
}

const labelOf = descriptor => {
  const label = descriptor !== null && typeof descriptor === 'object' ? descriptor.label : undefined;
  return label === undefined ? '' : usv(label, 'label');
};

// A sequence member is read once: an iterable that is not an array (a Set, a generator) becomes
// one here, so the checks before the encode and the encode itself see the same items.
const listed = value => value !== null && typeof value === 'object' && !Array.isArray(value) && typeof value[Symbol.iterator] === 'function' ? Array.from(value) : value;
/** `dict` with `key` read once and listed; `dict` itself when that changes nothing. */
function withListed(dict, key) {
  if (dict === null || typeof dict !== 'object') return dict;
  const value = dict[key], list = listed(value);
  return list === value ? dict : Object.create(dict, { [key]: { value: list, enumerable: true } });
}

const MAP_READ = 1, MAP_WRITE = 2;
const B = kind => 1 << KIND[kind];
const BUFFER = B('buffer'), TEXTURE = B('texture'), RENDER_PIPELINE = B('renderPipeline'), COMPUTE_PIPELINE = B('computePipeline'),
  BIND_GROUP = B('bindGroup'), QUERY_SET = B('querySet'), RENDER_BUNDLE = B('renderBundle');

export class GPUBuffer extends GPUObjectBase {
  #size; #usage; #mapState = 'unmapped'; #pending = null; #mapping = null;
  constructor(token, state, kind, id, label, size, usage, block) {
    super(token, state, kind, id, label);
    this.#size = size; this.#usage = usage;
    if (block) {
      this.#mapState = 'mapped';
      this.#mapping = { mode: MAP_WRITE, start: 0, end: size, views: [], block };
      state.mapped.add(this);
    }
  }
  get size() { return this.#size; }
  get usage() { return this.#usage; }
  get mapState() { return this.#mapState; }

  mapAsync(mode, offset = 0, size = undefined) {
    return promising(() => {
      const own = this[SLOT], state = own.state;
      const m = u32(mode, 'mapAsync: mode'), o = u64(offset, 'mapAsync: offset');
      const s = size === undefined ? undefined : u64(size, 'mapAsync: size');
      if (this.#mapState !== 'unmapped') {
        // Spec L3860: an early rejection, and the validation error native reports for it.
        if (!state.dead) ops.mapAsync(state.stream, own.id, 0, m, o, s);
        throw operationError(`mapAsync on a buffer that is ${this.#mapState}`);
      }
      // Spec: a lost device still leaves the map pending until its failure steps reject it.
      const { id, answer } = state.dead
        ? { id: state.nextRequest++, answer: Promise.resolve({ lost: true }) }
        : request(state);
      const rangeSize = s ?? Math.max(0, this.#size - o);
      this.#mapState = 'pending';
      this.#pending = id;
      if (!state.dead) ops.mapAsync(state.stream, own.id, id, m, o, s);
      return answer.then(result => {
        if (this.#pending !== id) throw abortError('the map was canceled by unmap()');
        this.#pending = null;
        if (result.lost) { this.#mapState = 'unmapped'; throw abortError('the device is lost'); }
        if (result.map) { this.#mapState = 'unmapped'; throw operationError(`mapAsync failed: ${result.map}`); }
        this.#mapState = 'mapped';
        this.#mapping = { mode: m, start: o, end: o + rangeSize, views: [], block: null };
        state.mapped.add(this);
      });
    });
  }

  getMappedRange(offset = 0, size = undefined) {
    const o = u64(offset, 'getMappedRange: offset');
    const mapping = this.#mapping;
    // Spec L4034: every failure here is an OperationError.
    if (!mapping) throw operationError(`getMappedRange on a buffer that is ${this.#mapState}`);
    const rangeSize = size === undefined ? Math.max(0, this.#size - o) : u64(size, 'getMappedRange: size');
    if (o % 8 !== 0) throw operationError(`getMappedRange: offset ${o} is not a multiple of 8`);
    if (rangeSize % 4 !== 0) throw operationError(`getMappedRange: size ${rangeSize} is not a multiple of 4`);
    if (o < mapping.start || o + rangeSize > mapping.end) throw operationError(`getMappedRange: ${o}+${rangeSize} is outside the mapped ${mapping.start}…${mapping.end}`);
    for (const view of mapping.views) {
      if (o < view.offset + view.size && view.offset < o + rangeSize) throw operationError(`getMappedRange: ${o}+${rangeSize} overlaps a range already handed out`);
    }
    let data;
    const own = this[SLOT], state = own.state;
    // Mapped at creation: the whole block when the whole buffer is asked for, else a copy of it.
    if (mapping.block) data = o === 0 && rangeSize === mapping.block.byteLength ? mapping.block : mapping.block.slice(o, o + rangeSize);
    else if (state.dead) data = new ArrayBuffer(rangeSize);
    else {
      flush(state);
      data = native('ReadMapped')?.(state.id, own.id, o, rangeSize) ?? new ArrayBuffer(rangeSize);
    }
    mapping.views.push({ offset: o, size: rangeSize, data });
    return data;
  }

  unmap() {
    const own = this[SLOT], state = own.state;
    if (this.#pending !== null) {
      const id = this.#pending;
      this.#pending = null;
      this.#mapState = 'unmapped';
      settle(state, { request: id, map: 'AbortError' });
      if (!state.dead) ops.unmap(state.stream, own.id);
      return;
    }
    const mapping = this.#mapping;
    if (!mapping) return;
    this.#mapping = null;
    this.#mapState = 'unmapped';
    state.mapped.delete(this);
    for (const view of mapping.views) {
      if (!state.dead && mapping.mode === MAP_WRITE) ops.writeMapped(state.stream, idOf(this), view.offset, view.data);
      // What getMappedRange handed out is detached, so no engine keeps a view past unmap.
      try { view.data.transfer?.(0); } catch {}
    }
    if (!state.dead) ops.unmap(state.stream, idOf(this));
  }

  destroy() {
    this.unmap();
    const own = this[SLOT], state = own.state;
    if (!state.dead) ops.destroy(state.stream, own.id);
  }
}

const TEXTURE_ATTRIBUTES = ['width', 'height', 'depthOrArrayLayers', 'mipLevelCount', 'sampleCount', 'dimension', 'format', 'usage', 'textureBindingViewDimension'];
export class GPUTexture extends GPUObjectBase {
  #attributes;
  constructor(token, state, kind, id, label, attributes) {
    super(token, state, kind, id, label);
    this.#attributes = attributes;
  }
  createView(descriptor) {
    const state = stateOf(this), d = dictionary(descriptor, 'createView');
    if (d.format !== undefined) checkFormat(state, d.format, 'createView: format');
    // Spec L5251: a swizzle string is four of r, g, b, a, 0, 1.
    if (d.swizzle !== undefined && !/^[rgba01]{4}$/.test(string(d.swizzle, 'createView: swizzle'))) throw typeError(`createView: swizzle '${d.swizzle}' is not four of rgba01`);
    const id = create(state, id => ops.createView(state.stream, id, idOf(this), d, state.ctx));
    return made(GPUTextureView, state, KIND.textureView, id, labelOf(d));
  }
  destroy() {
    const own = this[SLOT], state = own.state;
    if (!state.dead) ops.destroy(state.stream, own.id);
  }
  /** The attributes the spec reads back, for the binding's own modules. */
  static attributes(texture) { return texture.#attributes; }
}
for (const name of TEXTURE_ATTRIBUTES) {
  Object.defineProperty(GPUTexture.prototype, name, { enumerable: true, configurable: true, get() { return GPUTexture.attributes(this)[name]; } });
}

export class GPUQuerySet extends GPUObjectBase {
  #type; #count;
  constructor(token, state, kind, id, label, type, count) {
    super(token, state, kind, id, label);
    this.#type = type; this.#count = count;
  }
  get type() { return this.#type; }
  get count() { return this.#count; }
  destroy() {
    const own = this[SLOT], state = own.state;
    if (!state.dead) ops.destroy(state.stream, own.id);
  }
}

export const GPUTextureView = kindClass('GPUTextureView');
export const GPUSampler = kindClass('GPUSampler');
export const GPUBindGroupLayout = kindClass('GPUBindGroupLayout');
export const GPUPipelineLayout = kindClass('GPUPipelineLayout');
export const GPUBindGroup = kindClass('GPUBindGroup');
export const GPUCommandBuffer = kindClass('GPUCommandBuffer');
export const GPURenderBundle = kindClass('GPURenderBundle');

export class GPUShaderModule extends GPUObjectBase {
  getCompilationInfo() {
    return promising(() => {
      const own = this[SLOT], state = own.state;
      if (state.dead) return new GPUCompilationInfo(INTERNAL, []);
      const { id, answer } = request(state);
      ops.getCompilationInfo(state.stream, own.id, id);
      return answer.then(result => new GPUCompilationInfo(INTERNAL, result.info ?? []));
    });
  }
}

function getBindGroupLayout(pipeline, index) {
  const state = stateOf(pipeline);
  const i = u32(index, 'getBindGroupLayout: index');
  const id = create(state, id => ops.getBindGroupLayout(state.stream, id, idOf(pipeline), i));
  return made(GPUBindGroupLayout, state, KIND.bindGroupLayout, id, '');
}
export class GPURenderPipeline extends GPUObjectBase { getBindGroupLayout(index) { return getBindGroupLayout(this, index); } }
export class GPUComputePipeline extends GPUObjectBase { getBindGroupLayout(index) { return getBindGroupLayout(this, index); } }

// Debug markers of encoders, passes and bundle encoders.
const debugMarkers = {
  pushDebugGroup(label) { const own = this[SLOT], state = own.state; ops.pushDebugGroup(state.stream, own.id, string(label, 'pushDebugGroup: groupLabel')); },
  popDebugGroup() { const own = this[SLOT]; ops.popDebugGroup(own.state.stream, own.id); },
  insertDebugMarker(label) { const own = this[SLOT], state = own.state; ops.insertDebugMarker(state.stream, own.id, string(label, 'insertDebugMarker: markerLabel')); },
};

export class GPUCommandEncoder extends GPUObjectBase {
  beginRenderPass(descriptor) {
    const own = this[SLOT], state = own.state;
    const id = create(state, id => ops.beginRenderPass(state.stream, id, own.id, descriptor, state.ctx));
    return new GPURenderPassEncoder(INTERNAL, state, KIND.renderPassEncoder, id, labelOf(descriptor));
  }
  beginComputePass(descriptor) {
    const own = this[SLOT], state = own.state;
    const id = create(state, id => ops.beginComputePass(state.stream, id, own.id, descriptor, state.ctx));
    return new GPUComputePassEncoder(INTERNAL, state, KIND.computePassEncoder, id, labelOf(descriptor));
  }
  copyBufferToBuffer(source, a, b, c, d) {
    const own = this[SLOT], state = own.state;
    const src = ref(source, BUFFER, false, state, 'copyBufferToBuffer: source');
    // The short form: (source, destination, size?).
    if (isObject(a)) {
      const dst = ref(a, BUFFER, false, state, 'copyBufferToBuffer: destination');
      ops.copyBufferToBuffer(state.stream, own.id, src, 0, dst, 0, b);
      return;
    }
    const dst = ref(b, BUFFER, false, state, 'copyBufferToBuffer: destination');
    ops.copyBufferToBuffer(state.stream, own.id, src, a, dst, c, d);
  }
  copyBufferToTexture(source, destination, size) { const own = this[SLOT], state = own.state; ops.copyBufferToTexture(state.stream, own.id, source, destination, size, state.ctx); }
  copyTextureToBuffer(source, destination, size) { const own = this[SLOT], state = own.state; ops.copyTextureToBuffer(state.stream, own.id, source, destination, size, state.ctx); }
  copyTextureToTexture(source, destination, size) { const own = this[SLOT], state = own.state; ops.copyTextureToTexture(state.stream, own.id, source, destination, size, state.ctx); }
  clearBuffer(buffer, offset = 0, size = undefined) {
    const own = this[SLOT], state = own.state;
    ops.clearBuffer(state.stream, own.id, ref(buffer, BUFFER, false, state, 'clearBuffer: buffer'), offset, size);
  }
  resolveQuerySet(querySet, firstQuery, queryCount, destination, destinationOffset) {
    const own = this[SLOT], state = own.state;
    ops.resolveQuerySet(state.stream, own.id, ref(querySet, QUERY_SET, false, state, 'resolveQuerySet: querySet'), firstQuery, queryCount,
      ref(destination, BUFFER, false, state, 'resolveQuerySet: destination'), destinationOffset);
  }
  finish(descriptor) {
    const own = this[SLOT], state = own.state;
    const id = create(state, id => ops.finish(state.stream, id, own.id, descriptor, state.ctx));
    retire(this);
    return new GPUCommandBuffer(INTERNAL, state, KIND.commandBuffer, id, labelOf(descriptor));
  }
}
Object.assign(GPUCommandEncoder.prototype, debugMarkers);

// setBindGroup of render passes, compute passes and bundle encoders.
function setBindGroup(index, group, offsets, start, length) {
  const own = this[SLOT], state = own.state;
  const groupId = ref(group, BIND_GROUP, true, state, 'setBindGroup: bindGroup');
  if (offsets === undefined) { ops.setBindGroup(state.stream, own.id, index, groupId, EMPTY); return; }
  if (offsets instanceof Uint32Array) {
    const from = u64(start, 'setBindGroup: dynamicOffsetsDataStart'), count = u32(length, 'setBindGroup: dynamicOffsetsDataLength');
    // Spec L11563: the range must lie inside the data (CTS setBindGroup:u32array_start_and_length).
    if (from + count > offsets.length) throw rangeError(`setBindGroup: offsets ${from}…${from + count} run past the ${offsets.length} given`);
    scratch.length = count;
    for (let i = 0; i < count; i++) scratch[i] = offsets[from + i];
    ops.setBindGroup(state.stream, own.id, index, groupId, scratch);
    return;
  }
  ops.setBindGroup(state.stream, own.id, index, groupId, Array.isArray(offsets) ? offsets : sequenceOf(offsets));
}

// The commands render passes and bundle encoders share.
const renderCommands = {
  setPipeline(pipeline) {
    const own = this[SLOT], state = own.state;
    ops.setPipeline(state.stream, own.id, ref(pipeline, RENDER_PIPELINE, false, state, 'setPipeline: pipeline'));
  },
  setBindGroup,
  setVertexBuffer(slot, buffer, offset = 0, size = undefined) {
    const own = this[SLOT], state = own.state;
    ops.setVertexBuffer(state.stream, own.id, slot, ref(buffer, BUFFER, true, state, 'setVertexBuffer: buffer'), offset, size);
  },
  setIndexBuffer(buffer, format, offset = 0, size = undefined) {
    const own = this[SLOT], state = own.state;
    ops.setIndexBuffer(state.stream, own.id, ref(buffer, BUFFER, false, state, 'setIndexBuffer: buffer'), format, offset, size);
  },
  draw(vertexCount, instanceCount = 1, firstVertex = 0, firstInstance = 0) {
    const own = this[SLOT];
    ops.draw(own.state.stream, own.id, vertexCount, instanceCount, firstVertex, firstInstance);
  },
  drawIndexed(indexCount, instanceCount = 1, firstIndex = 0, baseVertex = 0, firstInstance = 0) {
    const own = this[SLOT];
    ops.drawIndexed(own.state.stream, own.id, indexCount, instanceCount, firstIndex, baseVertex, firstInstance);
  },
  drawIndirect(indirectBuffer, indirectOffset) {
    const own = this[SLOT], state = own.state;
    ops.drawIndirect(state.stream, own.id, ref(indirectBuffer, BUFFER, false, state, 'drawIndirect: indirectBuffer'), indirectOffset);
  },
  drawIndexedIndirect(indirectBuffer, indirectOffset) {
    const own = this[SLOT], state = own.state;
    ops.drawIndexedIndirect(state.stream, own.id, ref(indirectBuffer, BUFFER, false, state, 'drawIndexedIndirect: indirectBuffer'), indirectOffset);
  },
};

export class GPURenderPassEncoder extends GPUObjectBase {
  setViewport(x, y, width, height, minDepth, maxDepth) { const own = this[SLOT]; ops.setViewport(own.state.stream, own.id, x, y, width, height, minDepth, maxDepth); }
  setScissorRect(x, y, width, height) { const own = this[SLOT]; ops.setScissorRect(own.state.stream, own.id, x, y, width, height); }
  setBlendConstant(color) { const own = this[SLOT], state = own.state; ops.setBlendConstant(state.stream, own.id, color, state.ctx); }
  setStencilReference(reference) { const own = this[SLOT]; ops.setStencilReference(own.state.stream, own.id, reference); }
  beginOcclusionQuery(queryIndex) { const own = this[SLOT]; ops.beginOcclusionQuery(own.state.stream, own.id, queryIndex); }
  endOcclusionQuery() { const own = this[SLOT]; ops.endOcclusionQuery(own.state.stream, own.id); }
  executeBundles(bundles) { const own = this[SLOT], state = own.state; ops.executeBundles(state.stream, own.id, bundles, state.ctx); }
  end() {
    const own = this[SLOT];
    ops.end(own.state.stream, own.id);
    retire(this);
  }
}
Object.assign(GPURenderPassEncoder.prototype, renderCommands, debugMarkers);

export class GPUComputePassEncoder extends GPUObjectBase {
  setPipeline(pipeline) {
    const own = this[SLOT], state = own.state;
    ops.setComputePipeline(state.stream, own.id, ref(pipeline, COMPUTE_PIPELINE, false, state, 'setPipeline: pipeline'));
  }
  dispatchWorkgroups(x, y = 1, z = 1) { const own = this[SLOT]; ops.dispatchWorkgroups(own.state.stream, own.id, x, y, z); }
  dispatchWorkgroupsIndirect(indirectBuffer, indirectOffset) {
    const own = this[SLOT], state = own.state;
    ops.dispatchWorkgroupsIndirect(state.stream, own.id, ref(indirectBuffer, BUFFER, false, state, 'dispatchWorkgroupsIndirect: indirectBuffer'), indirectOffset);
  }
  end() {
    const own = this[SLOT];
    ops.end(own.state.stream, own.id);
    retire(this);
  }
}
Object.assign(GPUComputePassEncoder.prototype, { setBindGroup }, debugMarkers);

export class GPURenderBundleEncoder extends GPUObjectBase {
  finish(descriptor) {
    const own = this[SLOT], state = own.state;
    const id = create(state, id => ops.finishBundle(state.stream, id, own.id, descriptor, state.ctx));
    retire(this);
    return made(GPURenderBundle, state, KIND.renderBundle, id, labelOf(descriptor));
  }
}
Object.assign(GPURenderBundleEncoder.prototype, renderCommands, debugMarkers);

function sequenceOf(value) {
  if (value === null || typeof value !== 'object' || typeof value[Symbol.iterator] !== 'function') throw typeError('setBindGroup: dynamicOffsets must be a sequence');
  return Array.from(value);
}

// --- Device-level calls -----------------------------------------------------------------------

// Formats that need a feature (spec L5489): without it they are a TypeError, as an unknown one is.
const TIER1 = new Set(['r16unorm', 'r16snorm', 'rg16unorm', 'rg16snorm', 'rgba16unorm', 'rgba16snorm']);
function formatFeature(format) {
  if (format.startsWith('bc')) return 'texture-compression-bc';
  if (format.startsWith('etc2') || format.startsWith('eac')) return 'texture-compression-etc2';
  if (format.startsWith('astc')) return 'texture-compression-astc';
  if (format === 'depth32float-stencil8') return 'depth32float-stencil8';
  if (TIER1.has(format)) return 'texture-formats-tier1';
  return null;
}
export function checkFormat(state, format, what) {
  const name = string(format, what);
  const feature = formatFeature(name);
  if (feature && !state.features.includes(feature)) throw typeError(`${what}: '${name}' needs the ${feature} feature, which this device does not have`);
}

function extentOf(size, what) {
  if (size !== null && typeof size === 'object' && typeof size[Symbol.iterator] === 'function') {
    const items = Array.from(size);
    return { width: u32(items[0] ?? 0, what), height: items.length > 1 ? u32(items[1], what) : 1, depthOrArrayLayers: items.length > 2 ? u32(items[2], what) : 1 };
  }
  const d = dictionary(size, what);
  return { width: u32(required(d, 'width', what), what), height: d.height === undefined ? 1 : u32(d.height, what), depthOrArrayLayers: d.depthOrArrayLayers === undefined ? 1 : u32(d.depthOrArrayLayers, what) };
}

export function createBuffer(state, descriptor) {
  const d = dictionary(descriptor, 'createBuffer');
  const size = u64(required(d, 'size', 'createBuffer'), 'createBuffer: size');
  const usage = u32(required(d, 'usage', 'createBuffer'), 'createBuffer: usage');
  const mapped = !!d.mappedAtCreation;
  // Spec L3656: a buffer mapped at creation is a whole number of words.
  if (mapped && size % 4 !== 0) throw rangeError(`createBuffer: size ${size} mapped at creation is not a multiple of 4`);
  // The mapping is allocated first: one too large throws RangeError (spec L3452) and makes nothing.
  const block = mapped ? new ArrayBuffer(size) : null;
  const id = create(state, id => ops.createBuffer(state.stream, id, d, state.ctx));
  return made(GPUBuffer, state, KIND.buffer, id, labelOf(d), size, usage, block);
}

export function createTexture(state, descriptor) {
  const given = dictionary(descriptor, 'createTexture');
  // Each member is read once, and the encode and the texture's attributes see the same values.
  const d = {
    label: given.label, size: listed(given.size), mipLevelCount: given.mipLevelCount, sampleCount: given.sampleCount,
    dimension: given.dimension, format: given.format, usage: given.usage, viewFormats: listed(given.viewFormats),
    textureBindingViewDimension: given.textureBindingViewDimension,
  };
  const format = required(d, 'format', 'createTexture');
  checkFormat(state, format, 'createTexture: format');
  if (Array.isArray(d.viewFormats)) for (const viewFormat of d.viewFormats) checkFormat(state, viewFormat, 'createTexture: viewFormats');
  const id = create(state, id => ops.createTexture(state.stream, id, d, state.ctx));
  const size = extentOf(d.size, 'createTexture: size');
  const dimension = d.dimension === undefined ? '2d' : String(d.dimension);
  return made(GPUTexture, state, KIND.texture, id, labelOf(d), Object.freeze({
    ...size, mipLevelCount: d.mipLevelCount === undefined ? 1 : u32(d.mipLevelCount, 'mipLevelCount'),
    sampleCount: d.sampleCount === undefined ? 1 : u32(d.sampleCount, 'sampleCount'), dimension, format: String(format),
    usage: u32(d.usage, 'usage'), textureBindingViewDimension: bindingViewDimension(state, d.textureBindingViewDimension, dimension, size.depthOrArrayLayers),
  }));
}

/** Spec: undefined on a core device; elsewhere the descriptor's, else the one `dimension` implies. */
export function bindingViewDimension(state, given, dimension, layers) {
  if (state.features.includes('core-features-and-limits')) return undefined;
  return given ?? (dimension === '2d' ? (layers === 1 ? '2d' : '2d-array') : dimension);
}

/** A texture made outside the stream (a canvas slot), adopted under a fresh id. */
export function adoptTexture(state, id, label, attributes) {
  return made(GPUTexture, state, KIND.texture, id, label, Object.freeze(attributes));
}

function simple(Class, kind, op) {
  return (state, descriptor) => {
    const d = dictionary(descriptor, op);
    const id = create(state, id => ops[op](state.stream, id, d, state.ctx));
    return made(Class, state, kind, id, labelOf(d));
  };
}
export const createSampler = simple(GPUSampler, KIND.sampler, 'createSampler');
export const createPipelineLayout = simple(GPUPipelineLayout, KIND.pipelineLayout, 'createPipelineLayout');
export const createBindGroup = simple(GPUBindGroup, KIND.bindGroup, 'createBindGroup');
const PIPELINE_LAYOUT = B('pipelineLayout');
export function createShaderModule(state, descriptor) {
  const d = withListed(dictionary(descriptor, 'createShaderModule'), 'compilationHints');
  // Hints are type-checked only (spec: createShaderModule): native never sees them.
  const hints = d.compilationHints;
  if (hints !== undefined) {
    if (!Array.isArray(hints)) throw typeError('createShaderModule: compilationHints must be a sequence');
    hints.forEach((hint, i) => {
      const what = `createShaderModule: compilationHints[${i}]`, h = dictionary(hint, what);
      usv(required(h, 'entryPoint', what), `${what}.entryPoint`);
      const { layout } = h;
      if (layout === undefined || layout === 'auto') return;
      if (typeof layout === 'string') throw typeError(`${what}.layout: '${layout}' is neither a GPUPipelineLayout nor 'auto'`);
      ref(layout, PIPELINE_LAYOUT, false, state, `${what}.layout`);
    });
  }
  const id = create(state, id => ops.createShaderModule(state.stream, id, d, state.ctx));
  return made(GPUShaderModule, state, KIND.shaderModule, id, labelOf(d));
}

export function createBindGroupLayout(state, descriptor) {
  const d = withListed(dictionary(descriptor, 'createBindGroupLayout'), 'entries');
  if (Array.isArray(d.entries)) for (const entry of d.entries) if (entry?.storageTexture?.format !== undefined) checkFormat(state, entry.storageTexture.format, 'createBindGroupLayout: storageTexture.format');
  const id = create(state, id => ops.createBindGroupLayout(state.stream, id, d, state.ctx));
  return made(GPUBindGroupLayout, state, KIND.bindGroupLayout, id, labelOf(d));
}

const SRC1 = new Set(['src1', 'one-minus-src1', 'src1-alpha', 'one-minus-src1-alpha']);
/** Checks what the spec throws for; answers `d` with its fragment targets listed. */
function checkRenderPipeline(state, given) {
  let d = given;
  const fragment = withListed(d.fragment, 'targets');
  if (fragment !== d.fragment) d = Object.create(d, { fragment: { value: fragment, enumerable: true } });
  const targets = d.fragment?.targets;
  if (Array.isArray(targets)) {
    for (const target of targets) {
      if (!target) continue;
      if (target.format !== undefined) checkFormat(state, target.format, 'createRenderPipeline: fragment.targets.format');
      // Spec L9313: a src1 factor needs dual-source-blending.
      for (const component of [target.blend?.color, target.blend?.alpha]) {
        for (const factor of [component?.srcFactor, component?.dstFactor]) {
          if (SRC1.has(factor) && !state.features.includes('dual-source-blending')) throw typeError(`createRenderPipeline: blend factor '${factor}' needs the dual-source-blending feature`);
        }
      }
    }
  }
  if (d.depthStencil?.format !== undefined) checkFormat(state, d.depthStencil.format, 'createRenderPipeline: depthStencil.format');
  return d;
}

export function createRenderPipeline(state, descriptor) {
  const d = checkRenderPipeline(state, dictionary(descriptor, 'createRenderPipeline'));
  const id = create(state, id => ops.createRenderPipeline(state.stream, id, 0, d, state.ctx));
  return made(GPURenderPipeline, state, KIND.renderPipeline, id, labelOf(d));
}

export function createComputePipeline(state, descriptor) {
  const d = dictionary(descriptor, 'createComputePipeline');
  const id = create(state, id => ops.createComputePipeline(state.stream, id, 0, d, state.ctx));
  return made(GPUComputePipeline, state, KIND.computePipeline, id, labelOf(d));
}

/** `create*PipelineAsync`: errors only reject the promise, as `GPUPipelineError`. */
export function createPipelineAsync(state, descriptor, render) {
  return promising(() => {
    const op = render ? 'createRenderPipeline' : 'createComputePipeline';
    const given = dictionary(descriptor, `${op}Async`);
    const d = render ? checkRenderPipeline(state, given) : given;
    const Class = render ? GPURenderPipeline : GPUComputePipeline, kind = render ? KIND.renderPipeline : KIND.computePipeline;
    if (state.dead) {
      // A lost device resolves with a pipeline, as the spec says (L8501).
      const id = create(state, () => {});
      return made(Class, state, kind, id, labelOf(d));
    }
    const { id: request_, answer } = request(state);
    let id;
    try {
      id = create(state, id => ops[op](state.stream, id, request_, d, state.ctx));
    } catch (error) {
      settle(state, { request: request_ });
      throw error;
    }
    const pipeline = made(Class, state, kind, id, labelOf(d));
    return answer.then(result => {
      if (result.pipeline) throw new GPUPipelineError(result.pipeline.message, { reason: result.pipeline.reason });
      return pipeline;
    });
  });
}

export function createCommandEncoder(state, descriptor) {
  const id = create(state, id => ops.createCommandEncoder(state.stream, id, descriptor, state.ctx));
  return new GPUCommandEncoder(INTERNAL, state, KIND.commandEncoder, id, labelOf(descriptor));
}

export function createRenderBundleEncoder(state, descriptor) {
  const d = withListed(dictionary(descriptor, 'createRenderBundleEncoder'), 'colorFormats');
  if (Array.isArray(d.colorFormats))
    for (const format of d.colorFormats) if (format !== null && format !== undefined) checkFormat(state, format, 'createRenderBundleEncoder: colorFormats');
  if (d.depthStencilFormat !== undefined) checkFormat(state, d.depthStencilFormat, 'createRenderBundleEncoder: depthStencilFormat');
  const id = create(state, id => ops.createRenderBundleEncoder(state.stream, id, d, state.ctx));
  return new GPURenderBundleEncoder(INTERNAL, state, KIND.renderBundleEncoder, id, labelOf(d));
}

const QUERY_TYPES = new Set(['occlusion', 'timestamp']);
export function createQuerySet(state, descriptor) {
  const d = dictionary(descriptor, 'createQuerySet');
  const type = enumValue(required(d, 'type', 'createQuerySet'), QUERY_TYPES, 'createQuerySet: type');
  // Spec L14778: timestamp queries need timestamp-query.
  if (type === 'timestamp' && !state.features.includes('timestamp-query')) throw typeError('createQuerySet: timestamp queries need the timestamp-query feature');
  const count = u32(required(d, 'count', 'createQuerySet'), 'createQuerySet: count');
  const id = create(state, id => ops.createQuerySet(state.stream, id, d, state.ctx));
  return made(GPUQuerySet, state, KIND.querySet, id, labelOf(d), type, count);
}

const FILTERS = new Set(['validation', 'out-of-memory', 'internal']);
export function pushErrorScope(state, filter) {
  const name = enumValue(filter, FILTERS, 'pushErrorScope: filter');
  state.scopes.push(name);
  if (!state.dead) ops.pushErrorScope(state.stream, name);
}

export function popErrorScope(state) {
  return promising(() => {
    // A lost device has no errors to give (L15928).
    if (state.dead) return null;
    if (!state.scopes.length) throw operationError('popErrorScope with no scope pushed');
    state.scopes.pop();
    const { id, answer } = request(state);
    ops.popErrorScope(state.stream, id);
    return answer.then(result => {
      if (result.lost) return null;
      if (result.scopeEmpty) throw operationError('popErrorScope with no scope pushed');
      return result.scope ? gpuError(result.scope) : null;
    });
  });
}

/** `queue.writeBuffer()`, with the content-timeline checks of spec L14346–14358. */
// WebIDL: a BufferSource over a detached buffer is a TypeError, also where nothing would be copied.
const detached = data => (isView(data) ? data.buffer : data).detached === true;

export function writeBuffer(state, buffer, bufferOffset, data, dataOffset = 0, size = undefined) {
  const id = ref(buffer, BUFFER, false, state, 'writeBuffer: buffer');
  if (detached(data)) throw typeError('writeBuffer: data is detached');
  let elements, bytesPer;
  if (isView(data) && !(data instanceof DataView)) { elements = data.length; bytesPer = data.BYTES_PER_ELEMENT; }
  else if (data instanceof DataView) { elements = data.byteLength; bytesPer = 1; }
  else if (data instanceof ArrayBuffer || (typeof SharedArrayBuffer === 'function' && data instanceof SharedArrayBuffer)) { elements = data.byteLength; bytesPer = 1; }
  else throw typeError('writeBuffer: data must be an ArrayBuffer or a view of one');
  const offset = typeof dataOffset === 'number' && (dataOffset >>> 0) === dataOffset ? dataOffset : u64(dataOffset, 'writeBuffer: dataOffset');
  const contents = size === undefined ? elements - offset
    : typeof size === 'number' && (size >>> 0) === size ? size : u64(size, 'writeBuffer: size');
  // dataOffset and size count elements of a TypedArray, bytes otherwise (CTS queue,writeBuffer:ranges).
  if (contents < 0 || offset + contents > elements) throw operationError(`writeBuffer: ${contents} elements from ${offset} run past the ${elements} given`);
  if ((contents * bytesPer) % 4 !== 0) throw operationError(`writeBuffer: ${contents * bytesPer} bytes is not a multiple of 4`);
  // The whole source is the stream's default range.
  if (offset !== 0 || size !== undefined) state.stream.range(offset, contents);
  ops.writeBuffer(state.stream, id, bufferOffset, data);
  bound(state);
}

export function writeTexture(state, destination, data, dataLayout, size) {
  if (!(ArrayBuffer.isView(data) || data instanceof ArrayBuffer || (typeof SharedArrayBuffer === 'function' && data instanceof SharedArrayBuffer)))
    throw typeError('writeTexture: data must be an ArrayBuffer or a view of one');
  if (detached(data)) throw typeError('writeTexture: data is detached');
  const narrow = texelRange(data, dataLayout, size);
  if (narrow) ops.writeTexture(state.stream, destination, narrow[0], narrow[1], narrow[2], state.ctx);
  else ops.writeTexture(state.stream, destination, data, dataLayout, size, state.ctx);
  bound(state);
}

// Below this a source crosses whole: narrowing it costs more than the bytes it saves.
const NARROW_BYTES = 64 << 10;
const whole = value => typeof value === 'number' && Number.isInteger(value) && value >= 0 && value <= 0xffffffff;

/**
 * `[bytes, layout, size]` covering only what a writeTexture reads: an engine's large staging
 * buffer, written a region at a time through `offset`, never crosses whole. An upper bound (texel
 * rows, not block rows); null for anything unusual, which crosses as given and validates natively.
 */
function texelRange(data, layout, size) {
  const total = data.byteLength;
  if (total < NARROW_BYTES || layout === null || typeof layout !== 'object') return null;
  if (size === null || typeof size !== 'object' || (!Array.isArray(size) && typeof size[Symbol.iterator] === 'function')) return null;
  const offset = layout.offset === undefined ? 0 : layout.offset, perRow = layout.bytesPerRow, perImage = layout.rowsPerImage;
  if (!whole(offset) || offset > total || (perRow !== undefined && !whole(perRow)) || (perImage !== undefined && !whole(perImage))) return null;
  const [height, depth] = Array.isArray(size) ? [size.length > 1 ? size[1] : 1, size.length > 2 ? size[2] : 1]
    : [size.height === undefined ? 1 : size.height, size.depthOrArrayLayers === undefined ? 1 : size.depthOrArrayLayers];
  if (perRow === undefined || !whole(height) || !whole(depth) || depth === 0 || height === 0) return null;
  const reach = perRow * ((perImage ?? height) * (depth - 1) + height);
  if (!Number.isSafeInteger(reach) || reach >= total - offset) return null;
  const bytes = new Uint8Array(isView(data) ? data.buffer : data, (isView(data) ? data.byteOffset : 0) + offset, reach);
  return [bytes, { offset: 0, bytesPerRow: perRow, rowsPerImage: perImage }, size];
}

/** `queue.submit()`: the command buffers are consumed; the stream crosses at the task's end. */
export function submit(state, given) {
  const buffers = listed(given);
  ops.submit(state.stream, buffers, state.ctx);
  for (let i = 0; i < buffers.length; i++) if (isObject(buffers[i]) && stateOf(buffers[i]) === state) retire(buffers[i]);
  bound(state);
}

/**
 * `queue.copyExternalImageToTexture`: an `ImageBitmap` or `ImageData`; an `OffscreenCanvas`
 * with no context copies transparent black, as the standard's empty bitmap, and one with a WebGPU
 * context is refused. A flush point: the copy reads its source at the call.
 */
const COLOR_SPACES = new Set(['srgb', 'display-p3']);
let warnedColorSpace = false;

export function copyExternalImageToTexture(state, source, destination, copySize) {
  const info = dictionary(source, 'copyExternalImageToTexture: source');
  const target = dictionary(destination, 'copyExternalImageToTexture: destination');
  const colorSpace = target.colorSpace === undefined ? 'srgb' : enumValue(target.colorSpace, COLOR_SPACES, 'copyExternalImageToTexture: destination.colorSpace');
  if (colorSpace !== 'srgb' && !warnedColorSpace) { warnedColorSpace = true; warn('copyExternalImageToTexture: a destination colorSpace other than srgb copies as srgb'); }
  const image = required(info, 'source', 'copyExternalImageToTexture: source');
  const [x, y] = origin2D(info.origin);
  const flipY = !!info.flipY;
  const [width, height, depth] = extent3D(copySize);
  let id, temp = 0, w, h;
  if (image instanceof ImageBitmap) { id = bitmapId(image); w = image.width; h = image.height; }
  else if (image instanceof ImageData) { w = image.width; h = image.height; }
  else if (image instanceof OffscreenCanvas) { w = image.width; h = image.height; }
  else throw typeError('copyExternalImageToTexture: a View copies from an ImageBitmap, ImageData or OffscreenCanvas');
  if (x + width > w || y + height > h || depth > 1)
    throw operationError(`copyExternalImageToTexture: the copy of ${width}×${height}×${depth} from (${x}, ${y}) reaches past the ${w}×${h} source`);
  if (image instanceof ImageBitmap && !id) throw invalidState('copyExternalImageToTexture: the ImageBitmap is closed');
  if (image instanceof OffscreenCanvas) {
    if (!w || !h) throw invalidState('copyExternalImageToTexture: the OffscreenCanvas has no pixels');
    const ctx = canvasContextOf(image);
    if (ctx instanceof OffscreenCanvasRenderingContext2D) id = bitmapIdOf2D(ctx);
    else if (ctx) throw new DOMException('copyExternalImageToTexture: View copies no WebGPU canvas; use ImageData or ImageBitmap, or copy its texture with copyTextureToTexture', 'NotSupportedError');
    else id = 0;
  }
  if (image instanceof ImageData) id = temp = pixelsBitmap(image);
  try {
    ops.copyExternalImageToTexture(state.stream, id, x, y, flipY, destination, copySize, state.ctx);
    flush(state);
  } finally {
    if (temp) globalThis.__lingxiaBitmapClose?.(temp);
  }
}

const iterable = value => value !== null && typeof value === 'object' && typeof value[Symbol.iterator] === 'function';

/** `GPUOrigin2D` as `[x, y]`: a sequence of at most two, or a dictionary. */
function origin2D(value, what) {
  if (value === undefined) return [0, 0];
  if (iterable(value)) {
    const items = Array.from(value);
    if (items.length > 2) throw typeError(`${what}: a GPUOrigin2D sequence holds at most 2 values, not ${items.length}`);
    return [items.length > 0 ? u32(items[0], what) : 0, items.length > 1 ? u32(items[1], what) : 0];
  }
  const d = dictionary(value, what);
  return [d.x === undefined ? 0 : u32(d.x, what), d.y === undefined ? 0 : u32(d.y, what)];
}

/** `GPUExtent3D` as `[width, height, depth]`: a sequence of one to three, or a dictionary. */
function extent3D(value, what) {
  if (iterable(value)) {
    const items = Array.from(value);
    if (items.length < 1 || items.length > 3) throw typeError(`${what}: a GPUExtent3D sequence holds 1 to 3 values, not ${items.length}`);
    return [u32(items[0], what), items.length > 1 ? u32(items[1], what) : 1, items.length > 2 ? u32(items[2], what) : 1];
  }
  const d = dictionary(value, what);
  const one = key => (d[key] === undefined ? 1 : u32(d[key], what));
  return [u32(required(d, 'width', what), what), one('height'), one('depthOrArrayLayers')];
}

// A task that never yields still crosses: past this many bytes, at a queue op's end.
const STREAM_CAP = 4 << 20;

function bound(state) {
  const s = state.stream;
  if (s.length * 4 + s.arenaLength > STREAM_CAP) flush(state);
}

export function onSubmittedWorkDone(state) {
  return promising(() => {
    if (state.dead) return undefined;
    const { id, answer } = request(state);
    ops.onSubmittedWorkDone(state.stream, id);
    return answer.then(() => undefined);
  });
}

// The hook's raw creation, for setup in tests and the bench.
const CLASSES = {
  [KIND.buffer]: GPUBuffer, [KIND.texture]: GPUTexture, [KIND.textureView]: GPUTextureView, [KIND.sampler]: GPUSampler,
  [KIND.bindGroupLayout]: GPUBindGroupLayout, [KIND.pipelineLayout]: GPUPipelineLayout, [KIND.bindGroup]: GPUBindGroup,
  [KIND.shaderModule]: GPUShaderModule, [KIND.renderPipeline]: GPURenderPipeline, [KIND.computePipeline]: GPUComputePipeline,
  [KIND.querySet]: GPUQuerySet, [KIND.renderBundle]: GPURenderBundle,
};

/** Encodes create op `name` with `args` after the new id: the hook's way to make setup objects. */
export function rawCreate(state, name, ...args) {
  const op = ops.OPS[ops.OP[name] - 1];
  if (!op || op[1][0]?.[1]?.[0] !== ops.T.new) throw typeError(`${name} creates no object`);
  const kind = op[1][0][1][1];
  // A wrapper argument (createView's texture) crosses as its id.
  const ids = args.map(arg => isObject(arg) ? ref(arg, ~0, false, state, name) : arg);
  const id = create(state, id => ops[name](state.stream, id, ...ids, state.ctx));
  const descriptor = args.at(-1);
  if (kind === KIND.buffer) return made(GPUBuffer, state, kind, id, labelOf(descriptor), descriptor.size, descriptor.usage, descriptor.mappedAtCreation ? new ArrayBuffer(descriptor.size) : null);
  if (kind === KIND.texture) return made(GPUTexture, state, kind, id, labelOf(descriptor), Object.freeze({ ...extentOf(descriptor.size, name), format: descriptor.format }));
  return made(CLASSES[kind] ?? GPUObjectBase, state, kind, id, labelOf(dictionary(descriptor, name)));
}

export const objectInterfaces = {
  GPUBuffer, GPUTexture, GPUTextureView, GPUSampler, GPUBindGroupLayout, GPUPipelineLayout, GPUBindGroup, GPUShaderModule,
  GPURenderPipeline, GPUComputePipeline, GPUCommandEncoder, GPURenderPassEncoder, GPUComputePassEncoder, GPUCommandBuffer,
  GPURenderBundleEncoder, GPURenderBundle, GPUQuerySet,
};
