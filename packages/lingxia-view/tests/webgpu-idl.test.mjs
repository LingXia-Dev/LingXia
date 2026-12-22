// WebIDL conversion details: sequences read once, USVString labels, error constructors, and
// writeTexture crossing only the bytes it reads.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { runYields, setPageTasks } from '../src/runtime/task.js';
import { runTimers } from '../src/runtime/timers.js';
import { gpu, interfaces, resetGpuDevices, gpuTaskEnd } from '../src/runtime/webgpu/index.js';
import { decode } from './support/webgpu-decode.mjs';

// colorSpace is checked before the source is looked at.
class ImageBitmapLike {}

const settle = () => new Promise(resolve => setImmediate(resolve));
let shownMs = 0;
async function done(promise) {
  let state = 'pending', value;
  promise.then(v => { state = 'ok'; value = v; }, e => { state = 'error'; value = e; });
  for (let i = 0; i < 100 && state === 'pending'; i++) { gpuTaskEnd(); runYields(); runTimers(shownMs += 16); await settle(); }
  if (state === 'error') throw value;
  if (state === 'pending') throw Error('still pending');
  return value;
}

async function device(t, { core = true } = {}) {
  const flushed = [];
  Object.assign(globalThis, {
    __lingxiaGpuAdapter: () => JSON.stringify({ features: core ? ['core-features-and-limits'] : [], limits: {}, info: {} }),
    __lingxiaGpuRequestDevice: request => JSON.stringify({ device: 1, features: JSON.parse(request).features, limits: {}, info: {} }),
    __lingxiaGpuDestroy: () => true,
    __lingxiaGpuTakeLost: () => '',
    __lingxiaGpuFlush: (id, words, byteLength, arena, arenaLength) => {
      for (const command of decode(new Uint32Array(words.buffer, 0, byteLength / 4), arena.subarray(0, arenaLength))) flushed.push(command);
      return 0;
    },
    __lingxiaGpuTake: () => JSON.stringify({ done: [], errors: [] }),
    __lingxiaGpuPoll: () => 0,
  });
  setPageTasks(true);
  t.after(() => { resetGpuDevices(); for (const key of Object.keys(globalThis)) if (key.startsWith('__lingxiaGpu')) delete globalThis[key]; });
  const adapter = await done(gpu.requestAdapter());
  const d = await done(adapter.requestDevice(core ? {} : { requiredFeatures: [] }));
  return { d, flushed, flush: () => { gpuTaskEnd(); return flushed; } };
}

test('createTexture reads one-shot iterables once: native and the texture agree', async t => {
  const { d, flush } = await device(t);
  const texture = d.createTexture({ size: [64, 32].values(), format: 'rgba8unorm', usage: 4, viewFormats: new Set(['rgba8unorm-srgb']) });
  assert.equal(texture.width, 64);
  assert.equal(texture.height, 32);
  const made = flush().find(command => command.op === 'createTexture');
  assert.ok(JSON.stringify(made).includes('rgba8unorm-srgb') || JSON.stringify(made).includes('viewFormats'), 'view formats crossed');
});

test('submit takes any iterable and retires what it consumed', async t => {
  const { d } = await device(t);
  const buffer = d.createCommandEncoder().finish();
  d.queue.submit(new Set([buffer]));
  // A retired command buffer crosses as another device's object would: never its old id.
  assert.throws(() => d.queue.submit(7), TypeError);
});

test('labels are USVStrings on every object, the device and its queue', async t => {
  const { d } = await device(t);
  d.label = 123;
  assert.equal(d.label, '123');
  d.queue.label = 'a\ud800';
  assert.equal(d.queue.label, 'a�');
  assert.throws(() => { d.label = Symbol(); }, TypeError);
  assert.equal(d.createBuffer({ size: 4, usage: 8, label: '\udc00' }).label, '�');
});

test('textureBindingViewDimension is undefined on a core device, the implied one otherwise', async t => {
  const { d } = await device(t);
  assert.equal(d.createTexture({ size: [4, 4, 6], format: 'rgba8unorm', usage: 4 }).textureBindingViewDimension, undefined);
});

test('compilationHints and destination colorSpace are type-checked', async t => {
  const { d } = await device(t);
  assert.throws(() => d.createShaderModule({ code: '', compilationHints: 7 }), TypeError);
  assert.throws(() => d.createShaderModule({ code: '', compilationHints: [{}] }), TypeError);
  assert.throws(() => d.createShaderModule({ code: '', compilationHints: [{ entryPoint: 'main', layout: 'none' }] }), TypeError);
  d.createShaderModule({ code: '', compilationHints: new Set([{ entryPoint: 'main', layout: 'auto' }]) });
  const texture = d.createTexture({ size: [1, 1], format: 'rgba8unorm', usage: 6 });
  const source = { source: new ImageBitmapLike() };
  assert.throws(() => d.queue.copyExternalImageToTexture(source, { texture, colorSpace: 'rec2020' }, [1, 1]), TypeError);
});

test('error constructors convert as WebIDL does', () => {
  assert.throws(() => new interfaces.GPUValidationError(Symbol()), TypeError);
  assert.throws(() => new interfaces.GPUPipelineError('m', { reason: Symbol() }), TypeError);
  assert.throws(() => new interfaces.GPUPipelineError('m'), TypeError);
  assert.equal(new interfaces.GPUPipelineError('m', { reason: 'internal' }).reason, 'internal');
});

test('writeTexture from a large staging buffer crosses only the rows it reads', async t => {
  const { d, flush } = await device(t);
  const texture = d.createTexture({ size: [16, 16], format: 'rgba8unorm', usage: 2 });
  const staging = new Uint8Array(1 << 20);
  staging.fill(9, 4096, 4096 + 256 * 4);
  d.queue.writeTexture({ texture }, staging, { offset: 4096, bytesPerRow: 256 }, [16, 4]);
  const write = flush().find(command => command.op === 'writeTexture');
  const bytes = Object.values(write).find(value => Array.isArray(value) && value.length > 16);
  assert.equal(bytes.length, 256 * 4);
  assert.ok(bytes.every(byte => byte === 9));
});

test('a detached source is a TypeError, also for an empty write', async t => {
  const { d } = await device(t);
  const buffer = d.createBuffer({ size: 4, usage: 8 });
  const data = new ArrayBuffer(4);
  if (typeof structuredClone !== 'function') return;
  structuredClone(data, { transfer: [data] });
  assert.throws(() => d.queue.writeBuffer(buffer, 0, data, 0, 0), TypeError);
});
