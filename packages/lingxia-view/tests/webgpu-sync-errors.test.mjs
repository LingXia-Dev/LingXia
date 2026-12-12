// One test per row of the synchronous-error table (src/runtime/webgpu/sync-errors.js), named by
// the row's id; the last test fails if a row has none.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runYields, setPageTasks } from '../src/runtime/task.js';
import { runTimers } from '../src/runtime/timers.js';
import { gpu, interfaces, resetGpuDevices, gpuTaskEnd } from '../src/runtime/webgpu/index.js';
import { SYNC_ERRORS } from '../src/runtime/webgpu/sync-errors.js';
import { decode } from './support/webgpu-decode.mjs';

const settle = () => new Promise(resolve => setImmediate(resolve));
// The page's shown time: WebGPU polls on the page's timers, as on a device.
let shownMs = 0;
async function done(promise) {
  let state = 'pending', value;
  promise.then(v => { state = 'ok'; value = v; }, e => { state = 'error'; value = e; });
  // Each turn ends the task, as native does: what the task queued crosses then.
  for (let i = 0; i < 100 && state === 'pending'; i++) { gpuTaskEnd(); runYields(); runTimers(shownMs += 16); await settle(); }
  if (state === 'error') throw value;
  if (state === 'pending') throw Error('still pending');
  return value;
}
const name = promise => done(promise).then(() => 'ok', error => error.name);
const thrown = run => { try { run(); return 'ok'; } catch (error) { return error.name; } };

// A fake native side: flushes are decoded and recorded, and `answer(command)` may settle a
// request the way native would.
async function device(t, { features = [], answer } = {}) {
  const flushed = [], news = [];
  Object.assign(globalThis, {
    __lingxiaGpuAdapter: () => JSON.stringify({ features: ['core-features-and-limits', ...features], limits: {}, info: {} }),
    __lingxiaGpuRequestDevice: request => JSON.stringify({ device: 1, features: JSON.parse(request).features, limits: {}, info: {} }),
    __lingxiaGpuDestroy: () => true,
    __lingxiaGpuTakeLost: () => '',
    __lingxiaGpuFlush: (id, words, byteLength, arena, arenaLength) => {
      for (const command of decode(new Uint32Array(words.buffer, 0, byteLength / 4), arena.subarray(0, arenaLength))) {
        flushed.push(command);
        const item = answer?.(command);
        if (item) news.push(item);
      }
      return news.length ? 1 : 0;
    },
    __lingxiaGpuTake: () => JSON.stringify({ done: news.splice(0), errors: [] }),
    __lingxiaGpuPoll: () => 0,
    __lingxiaGpuReadMapped: (id, buffer, offset, size) => new Uint8Array(size).fill(7).buffer,
  });
  setPageTasks(true);
  t.after(() => { resetGpuDevices(); for (const key of Object.keys(globalThis)) if (key.startsWith('__lingxiaGpu')) delete globalThis[key]; });
  const adapter = await done(gpu.requestAdapter());
  return { gpu: await done(adapter.requestDevice({ requiredFeatures: features })), flushed };
}
// Native's answer to maps: mapped, unless the range is misaligned (as native checks).
const maps = command => command.op === 'mapAsync' && command.request
  ? { request: command.request, map: command.offset % 8 ? 'OperationError' : null } : null;

test('A1 a required member missing is a TypeError', async t => {
  const { gpu: d } = await device(t);
  assert.equal(thrown(() => d.createBuffer({ usage: 1 })), 'TypeError');
  assert.equal(thrown(() => d.createShaderModule({})), 'TypeError');
  assert.equal(thrown(() => d.createBindGroupLayout({})), 'TypeError');
});

test('A2 a value outside its enum is a TypeError', async t => {
  const { gpu: d } = await device(t);
  assert.equal(thrown(() => d.createSampler({ magFilter: 'cubic' })), 'TypeError');
  assert.equal(thrown(() => d.pushErrorScope('everything')), 'TypeError');
  assert.equal(thrown(() => d.createTexture({ size: [1], format: 'rgba9unorm', usage: 4 })), 'TypeError');
});

test('A3 [EnforceRange] integers out of range are TypeErrors', async t => {
  const { gpu: d } = await device(t);
  assert.equal(thrown(() => d.createBuffer({ size: -4, usage: 1 })), 'TypeError');
  assert.equal(thrown(() => d.createBuffer({ size: 2 ** 53, usage: 1 })), 'TypeError');
  assert.equal(thrown(() => d.createBuffer({ size: 4, usage: NaN })), 'TypeError');
  const pass = d.createCommandEncoder().beginRenderPass({ colorAttachments: [] });
  // CTS dynamic_state:setScissorRect,x_y_width_height_nonnegative.
  assert.equal(thrown(() => pass.setScissorRect(-1, 0, 0, 0)), 'TypeError');
  assert.equal(thrown(() => pass.draw(2 ** 32)), 'TypeError');
});

test('A4 restricted floats and doubles reject NaN and Infinity', async t => {
  const { gpu: d } = await device(t);
  const pass = d.createCommandEncoder().beginRenderPass({ colorAttachments: [] });
  assert.equal(thrown(() => pass.setViewport(0, 0, NaN, 1, 0, 1)), 'TypeError');
  assert.equal(thrown(() => pass.setBlendConstant([0, 0, Infinity, 1])), 'TypeError');
  const module = d.createShaderModule({ code: '' });
  // CTS compute_pipeline:overrides,value,type_error.
  assert.equal(thrown(() => d.createComputePipeline({ layout: 'auto', compute: { module, constants: { cf: NaN } } })), 'TypeError');
  assert.equal(await name(d.createComputePipelineAsync({ layout: 'auto', compute: { module, constants: { cf: Infinity } } })), 'TypeError');
});

test('A5 an argument of the wrong kind is a TypeError', async t => {
  const { gpu: d } = await device(t);
  const buffer = d.createBuffer({ size: 16, usage: 8 });
  const pass = d.createCommandEncoder().beginRenderPass({ colorAttachments: [] });
  assert.equal(thrown(() => pass.setPipeline(buffer)), 'TypeError');
  assert.equal(thrown(() => pass.setPipeline({})), 'TypeError');
  assert.equal(thrown(() => pass.setIndexBuffer(null, 'uint16')), 'TypeError');
  assert.equal(thrown(() => d.createBindGroup({ layout: buffer, entries: [] })), 'TypeError');
});

test('B1 createBuffer mappedAtCreation with a size not a multiple of 4 is a RangeError', async t => {
  const { gpu: d } = await device(t);
  // CTS buffer,create:size.
  assert.equal(thrown(() => d.createBuffer({ size: 6, usage: 1, mappedAtCreation: true })), 'RangeError');
  assert.equal(thrown(() => d.createBuffer({ size: 6, usage: 1 })), 'ok');
  assert.equal(d.createBuffer({ size: 8, usage: 1, mappedAtCreation: true }).mapState, 'mapped');
});

test('B2 a mapping that cannot be allocated is a RangeError', async t => {
  const { gpu: d } = await device(t);
  assert.equal(thrown(() => d.createBuffer({ size: 2 ** 52, usage: 1, mappedAtCreation: true })), 'RangeError');
});

test('B3 getMappedRange outside its mapping is an OperationError', async t => {
  const { gpu: d } = await device(t, { answer: maps });
  const buffer = d.createBuffer({ size: 64, usage: 1 });
  assert.equal(thrown(() => buffer.getMappedRange()), 'OperationError', 'unmapped');
  const pending = buffer.mapAsync(1, 16, 32);
  assert.equal(thrown(() => buffer.getMappedRange(16, 8)), 'OperationError', 'pending');
  await done(pending);
  assert.equal(thrown(() => buffer.getMappedRange(20, 8)), 'OperationError', 'offset % 8');
  assert.equal(thrown(() => buffer.getMappedRange(16, 6)), 'OperationError', 'size % 4');
  assert.equal(thrown(() => buffer.getMappedRange(8, 8)), 'OperationError', 'before the mapping');
  assert.equal(thrown(() => buffer.getMappedRange(40, 16)), 'OperationError', 'past the mapping');
  const range = buffer.getMappedRange(16, 8);
  assert.deepEqual([...new Uint8Array(range)], [7, 7, 7, 7, 7, 7, 7, 7], 'read at the call');
  assert.equal(thrown(() => buffer.getMappedRange(16, 16)), 'OperationError', 'overlapping');
  buffer.unmap();
  assert.equal(range.byteLength, 0, 'unmap detached it');
  buffer.destroy();
  assert.equal(thrown(() => buffer.getMappedRange()), 'OperationError', 'destroyed');
});

test('B4 mapAsync on a buffer not unmapped rejects early, and native reports it', async t => {
  const { gpu: d, flushed } = await device(t, { answer: maps });
  const buffer = d.createBuffer({ size: 16, usage: 1 });
  const first = buffer.mapAsync(1);
  // Early: the rejection settles before a queued microtask (CTS mapping:mapAsync,earlyRejection).
  let caught = false, early = false;
  const second = buffer.mapAsync(1);
  second.catch(() => { caught = true; });
  await new Promise(resolve => queueMicrotask(() => { early = caught; resolve(); }));
  assert.equal(early, true);
  assert.equal(await name(second), 'OperationError');
  await done(first);
  assert.equal(await name(buffer.mapAsync(1)), 'OperationError', 'mapped');
  gpuTaskEnd();
  assert.equal(flushed.filter(c => c.op === 'mapAsync' && c.request === 0).length, 2, 'native hears both, for the validation error');
});

test('B5 other mapAsync validation rejects deferred, as native decides it', async t => {
  const { gpu: d } = await device(t, { answer: maps });
  const buffer = d.createBuffer({ size: 64, usage: 1 });
  let caught = false, early = false;
  const map = buffer.mapAsync(1, 4);
  map.catch(() => { caught = true; });
  await new Promise(resolve => queueMicrotask(() => { early = caught; resolve(); }));
  assert.equal(early, false, 'deferred');
  assert.equal(await name(map), 'OperationError');
  assert.equal(buffer.mapState, 'unmapped');
});

test('B6 a lost device or unmap() rejects a pending map with AbortError', async t => {
  const { gpu: d } = await device(t);
  const a = d.createBuffer({ size: 16, usage: 1 }), b = d.createBuffer({ size: 16, usage: 1 });
  const cancelled = a.mapAsync(1);
  a.unmap();
  assert.equal(await name(cancelled), 'AbortError');
  const lost = b.mapAsync(1);
  d.destroy();
  assert.equal(await name(lost), 'AbortError');
  // On a lost device the map is still pending until its failure steps: a second map rejects
  // early with OperationError, and the first then with AbortError.
  const late = d.createBuffer({ size: 16, usage: 1 }), first = name(late.mapAsync(1));
  assert.equal(late.mapState, 'pending');
  assert.equal(await name(late.mapAsync(1)), 'OperationError');
  assert.equal(await first, 'AbortError', 'on a lost device');
  assert.equal(late.mapState, 'unmapped');
  const unmapped = d.createBuffer({ size: 16, usage: 1 }), cancel = unmapped.mapAsync(1);
  unmapped.unmap();
  assert.equal(await name(cancel), 'AbortError');
});

test('B7 writeBuffer ranges are checked in elements of a TypedArray, bytes otherwise', async t => {
  const { gpu: d } = await device(t);
  const buffer = d.createBuffer({ size: 64, usage: 8 });
  const write = (...args) => thrown(() => d.queue.writeBuffer(buffer, 0, ...args));
  assert.equal(write(new Uint8Array(15)), 'OperationError');
  assert.equal(write(new Uint8Array(15), 3), 'ok');
  assert.equal(write(new Uint16Array(16), 0, 7), 'OperationError');
  assert.equal(write(new Uint16Array(16), 9, 8), 'OperationError');
  assert.equal(write(new Float32Array(4), 1, 2), 'ok');
  assert.equal(write(new ArrayBuffer(16), 4, 8), 'ok');
  assert.equal(write(new ArrayBuffer(16), 4, 6), 'OperationError');
});

test('B8 setBindGroup with a Uint32Array range past its data is a RangeError', async t => {
  const { gpu: d } = await device(t);
  const pass = d.createCommandEncoder().beginComputePass();
  assert.equal(thrown(() => pass.setBindGroup(0, null, new Uint32Array(2), 1, 2)), 'RangeError');
  assert.equal(thrown(() => pass.setBindGroup(0, null, new Uint32Array(2), 1, 1)), 'ok');
});

test('B11 a texture format that needs a missing feature is a TypeError', async t => {
  const { gpu: d } = await device(t);
  assert.equal(thrown(() => d.createTexture({ size: [4, 4], format: 'bc1-rgba-unorm', usage: 4 })), 'TypeError');
  assert.equal(thrown(() => d.createTexture({ size: [4, 4], format: 'rgba8unorm', viewFormats: ['astc-4x4-unorm'], usage: 4 })), 'TypeError');
  assert.equal(thrown(() => d.createTexture({ size: [4, 4], format: 'depth32float-stencil8', usage: 16 })), 'TypeError');
  assert.equal(thrown(() => d.createRenderBundleEncoder({ colorFormats: ['etc2-rgb8unorm'] })), 'TypeError');
  assert.equal(thrown(() => d.createBindGroupLayout({ entries: [{ binding: 0, visibility: 4, storageTexture: { format: 'r16unorm' } }] })), 'TypeError');
  const texture = d.createTexture({ size: [4, 4], format: 'rgba8unorm', usage: 4 });
  assert.equal(thrown(() => texture.createView({ format: 'bc7-rgba-unorm' })), 'TypeError');
  const module = d.createShaderModule({ code: '' });
  assert.equal(thrown(() => d.createRenderPipeline({ layout: 'auto', vertex: { module }, depthStencil: { format: 'depth32float-stencil8' } })), 'TypeError');
});

test('B11 the format is allowed once its feature is enabled', async t => {
  const { gpu: d } = await device(t, { features: ['texture-compression-bc'] });
  assert.equal(thrown(() => d.createTexture({ size: [4, 4], format: 'bc1-rgba-unorm', usage: 4 })), 'ok');
});

test('B12 a createView swizzle that is not four of rgba01 is a TypeError', async t => {
  const { gpu: d } = await device(t);
  const texture = d.createTexture({ size: [4, 4], format: 'rgba8unorm', usage: 4 });
  assert.equal(thrown(() => texture.createView({ swizzle: 'rgbx' })), 'TypeError');
  assert.equal(thrown(() => texture.createView({ swizzle: 'rgb' })), 'TypeError');
  assert.equal(thrown(() => texture.createView({ swizzle: 'bgra' })), 'ok');
});

test('B13 a timestamp query set without timestamp-query is a TypeError', async t => {
  const { gpu: d } = await device(t);
  assert.equal(thrown(() => d.createQuerySet({ type: 'timestamp', count: 2 })), 'TypeError');
  const set = d.createQuerySet({ type: 'occlusion', count: 2 });
  assert.deepEqual([set.type, set.count], ['occlusion', 2]);
});

test('B14 a src1 blend factor without dual-source-blending is a TypeError', async t => {
  const blend = { color: { srcFactor: 'src1', dstFactor: 'zero' }, alpha: {} };
  for (const [features, expected] of [[[], 'TypeError'], [['dual-source-blending'], 'ok']]) {
    const { gpu: d } = await device(t, { features });
    const module = d.createShaderModule({ code: '' });
    assert.equal(thrown(() => d.createRenderPipeline({ layout: 'auto', vertex: { module }, fragment: { module, targets: [{ format: 'rgba8unorm', blend }] } })), expected);
    resetGpuDevices();
  }
});

test('B15 sequences of the wrong length are TypeErrors', async t => {
  const { gpu: d } = await device(t);
  assert.equal(thrown(() => d.createTexture({ size: [], format: 'rgba8unorm', usage: 4 })), 'TypeError');
  const encoder = d.createCommandEncoder();
  const texture = d.createTexture({ size: [4, 4], format: 'rgba8unorm', usage: 3 });
  assert.equal(thrown(() => encoder.copyTextureToTexture({ texture, origin: [0, 0, 0, 0] }, { texture }, [1])), 'TypeError');
  assert.equal(thrown(() => encoder.beginRenderPass({ colorAttachments: [{ view: texture, loadOp: 'clear', storeOp: 'store', clearValue: [0, 0, 0] }] })), 'TypeError');
});

test('C4 popErrorScope with an empty stack rejects; on a lost device it resolves null', async t => {
  const { gpu: d } = await device(t, { answer: command => command.op === 'popErrorScope' ? { request: command.request, scope: { kind: 'validation', message: 'bad' } } : null });
  assert.equal(await name(d.popErrorScope()), 'OperationError');
  d.pushErrorScope('validation');
  const error = await done(d.popErrorScope());
  assert.ok(error instanceof interfaces.GPUValidationError);
  assert.equal(error.message, 'bad');
  d.destroy();
  assert.equal(await done(d.popErrorScope()), null);
});

test('C5 an async pipeline rejects TypeError on conversion and GPUPipelineError on validation', async t => {
  const { gpu: d } = await device(t, { answer: command => command.op === 'createRenderPipeline' && command.request ? { request: command.request, pipeline: { reason: 'validation', message: 'no entry point' } } : null });
  const module = d.createShaderModule({ code: '' });
  assert.equal(await name(d.createRenderPipelineAsync({ layout: 'auto' })), 'TypeError');
  const failed = await done(d.createRenderPipelineAsync({ layout: 'auto', vertex: { module } })).catch(error => error);
  assert.ok(failed instanceof interfaces.GPUPipelineError);
  assert.equal(failed.reason, 'validation');
});

test('C1 C2 C3 C6 are the requestAdapter and requestDevice rejections (webgpu-device.test.mjs)', () => {
  const tests = readFileSync(new URL('./webgpu-device.test.mjs', import.meta.url), 'utf8');
  for (const phrase of ['unknown features and out-of-range limits are TypeErrors', 'a consumed adapter opens no second device', 'an unknown featureLevel', 'the fifth live device rejects OperationError', 'no current page rejects InvalidStateError']) {
    assert.ok(tests.includes(phrase), phrase);
  }
});

test('every row of the table has its test', () => {
  const source = readFileSync(new URL(import.meta.url), 'utf8');
  // B9 and B10 are the canvas's (webgpu-canvas.test.mjs); B16 is the documented deviation.
  const elsewhere = new Set(['B9', 'B10', 'B16']);
  for (const { id } of SYNC_ERRORS) {
    if (elsewhere.has(id)) continue;
    assert.match(source, new RegExp(`test\\('(?:[A-C]\\d+ )*${id}[ ']`), `row ${id} has no test`);
  }
});
