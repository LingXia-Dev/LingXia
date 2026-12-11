// The `GPU*` object classes. Every object is an id in its device's table and a command in its
// device's stream; the wrapper converts its arguments as WebIDL does and encodes, nothing more.
import * as ops from './generated/stream.js';
import { KIND } from './generated/stream.js';
import { FOREIGN } from './encode.js';
import { INTERNAL } from './setlike.js';
import { track } from './ids.js';
import { dictionary, operationError, rangeError, string, typeError, u32, u64 } from './idl.js';

import { native, words, PENDING } from './native.js';
const EMPTY = Object.freeze([]);
// Reused for setBindGroup's Uint32Array form, so its offsets cost no array of their own.
const scratch = [];

/** What every WebGPU object is: an id of a kind on one device, and a label. */
export class GPUObjectBase {
  #id; #kind; #state; #label;
  constructor(token, state, kind, id, label) {
    if (token !== INTERNAL) throw TypeError('Illegal constructor');
    this.#state = state; this.#kind = kind; this.#id = id; this.#label = label;
  }
  get label() { return this.#label; }
  set label(value) { this.#label = string(value, 'label'); }

  /** An argument's id: a TypeError for anything but an object of the kinds in `mask`. */
  static ref(o, mask, nullable, state, what) {
    if (o === null || o === undefined) {
      if (nullable) return 0;
      throw typeError(`${what}: a GPU object is required`);
    }
    if (typeof o !== 'object' || !(#id in o)) throw typeError(`${what}: not a WebGPU object`);
    if (((1 << o.#kind) & mask) === 0) throw typeError(`${what}: a ${o.constructor.name} is the wrong kind of object here`);
    // An object of another device crosses as one native reports a validation error for.
    return o.#state === state ? o.#id : FOREIGN;
  }
  static isObject(o) { return o !== null && typeof o === 'object' && #id in o; }
  static idOf(o) { return o.#id; }
  static stateOf(o) { return o.#state; }
  /** A consumed encoder or command buffer: its id went back, and any later use is invalid. */
  static retire(o) {
    const id = o.#id;
    if (id === FOREIGN) return;
    o.#id = FOREIGN;
    o.#state.ids.release(id);
  }
}
const { ref, isObject, idOf, stateOf, retire } = GPUObjectBase;

function kindClass(name) {
  const Class = class extends GPUObjectBase {};
  Object.defineProperty(Class, 'name', { value: name });
  return Class;
}

/** The context a device's walker resolves objects with. */
export function deviceContext(state) {
  return {
    resolve: (o, mask, nullable, what) => ref(o, mask, nullable, state, what),
    isObject,
  };
}

// Streams holding commands this task: each crosses when the task ends, if nothing flushed it first.
const pending = new Set();

/** A stream took its first command since it last crossed. */
export function pendingStream(state) {
  if (!pending.size) {
    // The task's end sends it: told through the shared word, or a call where there is none.
    const shared = words();
    if (shared) shared[0] |= PENDING; else native('Pending')?.();
  }
  pending.add(state);
}

/** Native, at the end of a page task that encoded: every stream it filled crosses. */
export function gpuTaskEnd() {
  for (const state of pending) flush(state);
  pending.clear();
}

/** Sends the device's stream to native, if it holds anything. */
export function flush(state) {
  pending.delete(state);
  const s = state.stream;
  if (s.length === 0) return;
  // Shared memory crosses as two lengths: native reads words and arena where they are.
  const answer = state.dead ? 0 : s.shared ? native('FlushShared')(state.id, s.length * 4, s.arenaLength)
    : native('Flush')?.(state.id, s.wordBytes, s.length * 4, s.arena, s.arenaLength) ?? 0;
  s.clear();
  if (answer !== 0) state.onFlushAnswer?.(answer);
}

/** A durable object: its id is freed, through the stream, once the wrapper is collected. */
function made(Class, state, kind, id, label) {
  const object = new Class(INTERNAL, state, kind, id, label);
  track(object, state, id);
  return object;
}

export const GPUBuffer = kindClass('GPUBuffer');
export const GPUTexture = kindClass('GPUTexture');
export const GPUTextureView = kindClass('GPUTextureView');
export const GPUSampler = kindClass('GPUSampler');
export const GPUBindGroupLayout = kindClass('GPUBindGroupLayout');
export const GPUPipelineLayout = kindClass('GPUPipelineLayout');
export const GPUBindGroup = kindClass('GPUBindGroup');
export const GPUShaderModule = kindClass('GPUShaderModule');
export const GPURenderPipeline = kindClass('GPURenderPipeline');
export const GPUComputePipeline = kindClass('GPUComputePipeline');
export const GPUCommandBuffer = kindClass('GPUCommandBuffer');
export const GPURenderBundle = kindClass('GPURenderBundle');
export const GPUQuerySet = kindClass('GPUQuerySet');

const RENDER_PIPELINE = 1 << KIND.renderPipeline, BIND_GROUP = 1 << KIND.bindGroup, BUFFER = 1 << KIND.buffer;

export class GPUCommandEncoder extends GPUObjectBase {
  beginRenderPass(descriptor) {
    const state = stateOf(this), id = state.ids.alloc();
    try {
      ops.beginRenderPass(state.stream, id, idOf(this), descriptor, state.ctx);
    } catch (error) {
      state.ids.release(id);
      throw error;
    }
    return new GPURenderPassEncoder(INTERNAL, state, KIND.renderPassEncoder, id, labelOf(descriptor));
  }
  finish(descriptor) {
    const state = stateOf(this), id = state.ids.alloc();
    try {
      ops.finish(state.stream, id, idOf(this), descriptor, state.ctx);
    } catch (error) {
      state.ids.release(id);
      throw error;
    }
    retire(this);
    return new GPUCommandBuffer(INTERNAL, state, KIND.commandBuffer, id, labelOf(descriptor));
  }
}

export class GPURenderPassEncoder extends GPUObjectBase {
  setPipeline(pipeline) {
    const state = stateOf(this);
    ops.setPipeline(state.stream, idOf(this), ref(pipeline, RENDER_PIPELINE, false, state, 'setPipeline: pipeline'));
  }
  setBindGroup(index, group, offsets, start, length) {
    const state = stateOf(this);
    const groupId = ref(group, BIND_GROUP, true, state, 'setBindGroup: bindGroup');
    if (offsets === undefined) { ops.setBindGroup(state.stream, idOf(this), index, groupId, EMPTY); return; }
    if (offsets instanceof Uint32Array) {
      const from = u64(start, 'setBindGroup: dynamicOffsetsDataStart'), count = u32(length, 'setBindGroup: dynamicOffsetsDataLength');
      // Spec L11563: the range must lie inside the data (CTS setBindGroup:u32array_start_and_length).
      if (from + count > offsets.length) throw rangeError(`setBindGroup: offsets ${from}…${from + count} run past the ${offsets.length} given`);
      scratch.length = count;
      for (let i = 0; i < count; i++) scratch[i] = offsets[from + i];
      ops.setBindGroup(state.stream, idOf(this), index, groupId, scratch);
      return;
    }
    ops.setBindGroup(state.stream, idOf(this), index, groupId, Array.isArray(offsets) ? offsets : sequenceOf(offsets));
  }
  setVertexBuffer(slot, buffer, offset = 0, size = undefined) {
    const state = stateOf(this);
    ops.setVertexBuffer(state.stream, idOf(this), slot, ref(buffer, BUFFER, true, state, 'setVertexBuffer: buffer'), offset, size);
  }
  setIndexBuffer(buffer, format, offset = 0, size = undefined) {
    const state = stateOf(this);
    ops.setIndexBuffer(state.stream, idOf(this), ref(buffer, BUFFER, false, state, 'setIndexBuffer: buffer'), format, offset, size);
  }
  draw(vertexCount, instanceCount = 1, firstVertex = 0, firstInstance = 0) {
    ops.draw(stateOf(this).stream, idOf(this), vertexCount, instanceCount, firstVertex, firstInstance);
  }
  drawIndexed(indexCount, instanceCount = 1, firstIndex = 0, baseVertex = 0, firstInstance = 0) {
    ops.drawIndexed(stateOf(this).stream, idOf(this), indexCount, instanceCount, firstIndex, baseVertex, firstInstance);
  }
  end() {
    ops.end(stateOf(this).stream, idOf(this));
    retire(this);
  }
}

export const GPUComputePassEncoder = kindClass('GPUComputePassEncoder');
export const GPURenderBundleEncoder = kindClass('GPURenderBundleEncoder');

function sequenceOf(value) {
  if (value === null || typeof value !== 'object' || typeof value[Symbol.iterator] !== 'function') throw typeError('setBindGroup: dynamicOffsets must be a sequence');
  return Array.from(value);
}

const labelOf = descriptor => descriptor !== null && typeof descriptor === 'object' && descriptor.label !== undefined ? string(descriptor.label, 'label') : '';

/** `device.createCommandEncoder()`. */
export function createCommandEncoder(state, descriptor) {
  const id = state.ids.alloc();
  try {
    ops.createCommandEncoder(state.stream, id, descriptor, state.ctx);
  } catch (error) {
    state.ids.release(id);
    throw error;
  }
  return new GPUCommandEncoder(INTERNAL, state, KIND.commandEncoder, id, labelOf(descriptor));
}

/** `queue.writeBuffer()`, with the content-timeline checks of spec L14346–14358. */
export function writeBuffer(state, buffer, bufferOffset, data, dataOffset = 0, size = undefined) {
  const id = ref(buffer, BUFFER, false, state, 'writeBuffer: buffer');
  let elements, bytesPer;
  if (ArrayBuffer.isView(data) && !(data instanceof DataView)) { elements = data.length; bytesPer = data.BYTES_PER_ELEMENT; }
  else if (data instanceof DataView) { elements = data.byteLength; bytesPer = 1; }
  else if (data instanceof ArrayBuffer || (typeof SharedArrayBuffer === 'function' && data instanceof SharedArrayBuffer)) { elements = data.byteLength; bytesPer = 1; }
  else throw typeError('writeBuffer: data must be an ArrayBuffer or a view of one');
  const offset = u64(dataOffset, 'writeBuffer: dataOffset');
  const contents = size === undefined ? elements - offset : u64(size, 'writeBuffer: size');
  // dataOffset and size count elements of a TypedArray, bytes otherwise (CTS queue,writeBuffer:ranges).
  if (contents < 0 || offset + contents > elements) throw operationError(`writeBuffer: ${contents} elements from ${offset} run past the ${elements} given`);
  if ((contents * bytesPer) % 4 !== 0) throw operationError(`writeBuffer: ${contents * bytesPer} bytes is not a multiple of 4`);
  state.stream.range(offset, contents);
  ops.writeBuffer(state.stream, id, bufferOffset, data);
}

/** `queue.submit()`: the command buffers are consumed, and the stream crosses now. */
export function submit(state, buffers) {
  ops.submit(state.stream, buffers, state.ctx);
  for (let i = 0; i < buffers.length; i++) if (isObject(buffers[i]) && stateOf(buffers[i]) === state) retire(buffers[i]);
  flush(state);
}

// The hook's raw creation, for setup in tests and the bench before the classes have methods.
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
  const id = state.ids.alloc();
  try {
    ops[name](state.stream, id, ...args, state.ctx);
  } catch (error) {
    state.ids.release(id);
    throw error;
  }
  const descriptor = args.at(-1);
  return made(CLASSES[kind] ?? GPUObjectBase, state, kind, id, labelOf(dictionary(descriptor, name)));
}

export const objectInterfaces = {
  GPUBuffer, GPUTexture, GPUTextureView, GPUSampler, GPUBindGroupLayout, GPUPipelineLayout, GPUBindGroup, GPUShaderModule,
  GPURenderPipeline, GPUComputePipeline, GPUCommandEncoder, GPURenderPassEncoder, GPUComputePassEncoder, GPUCommandBuffer,
  GPURenderBundleEncoder, GPURenderBundle, GPUQuerySet,
};
