import { test } from 'node:test';
import assert from 'node:assert/strict';
import { setFlagsFromString } from 'node:v8';
import { runInNewContext } from 'node:vm';
import { runYields, setPageTasks } from '../src/runtime/task.js';
import { gpu, interfaces, raw, resetGpuDevices, gpuTaskEnd } from '../src/runtime/webgpu/index.js';
import { Stream, FOREIGN } from '../src/runtime/webgpu/encode.js';
import * as ops from '../src/runtime/webgpu/generated/stream.js';
import { cases, encode, placeholders } from './support/webgpu-cases.mjs';
import { decode } from './support/webgpu-decode.mjs';

setFlagsFromString('--expose-gc');
const gc = runInNewContext('gc');
const settle = () => new Promise(resolve => setImmediate(resolve));
async function done(promise) {
  let state = 'pending', value;
  promise.then(v => { state = 'ok'; value = v; }, e => { state = 'error'; value = e; });
  for (let i = 0; i < 50 && state === 'pending'; i++) { runYields(); await settle(); }
  if (state === 'error') throw value;
  return value;
}

test('every op round-trips through the encoder, in both its full and minimal forms', () => {
  const all = cases();
  assert.equal(new Set(all.map(item => item.op)).size, ops.OPS.length);
  for (const item of all) {
    const { words, arena } = encode(item);
    assert.deepEqual(decode(words, arena), [item.expect], `${item.op} ${item.variant}`);
  }
});

test('a command that throws while converting leaves the stream as it was', () => {
  const s = new Stream();
  ops.setPipeline(s, 1, 2);
  const before = [s.length, s.arenaLength];
  assert.throws(() => ops.createShaderModule(s, 3, { label: 'x' }, placeholders), /createShaderModule: descriptor.code is required/);
  assert.throws(() => ops.beginRenderPass(s, 4, 5, { label: 'pass', colorAttachments: [{ view: { $id: 6 }, loadOp: 'clear', storeOp: 'nope' }] }, placeholders),
    /descriptor.colorAttachments.0.storeOp: 'nope' is not a valid value/);
  assert.throws(() => ops.drawIndexed(s, 1, -1, 1, 0, 0, 0), TypeError);
  assert.deepEqual([s.length, s.arenaLength], before);
  assert.deepEqual(decode(s.words.subarray(0, s.length), s.arena).map(c => c.op), ['setPipeline']);
});

test('setBindGroup offsets that outgrow the stream keep every word before them; a bad offset writes nothing', () => {
  const s = new Stream();
  while (s.length + 3 < s.capacity) ops.setPipeline(s, 1, 2);
  const pipelines = s.length / 3, offsets = Array.from({ length: 100 }, (_, i) => i * 256);
  ops.setBindGroup(s, 1, 0, 3, offsets);
  const before = s.length;
  assert.throws(() => ops.setBindGroup(s, 1, 1, 3, [0, -1]), TypeError);
  assert.equal(s.length, before);
  const commands = decode(s.words.subarray(0, s.length), s.arena);
  assert.equal(commands.length, pipelines + 1);
  assert.ok(commands.slice(0, pipelines).every(c => c.op === 'setPipeline' && c.pass === 1 && c.pipeline === 2));
  assert.deepEqual(commands.at(-1), { op: 'setBindGroup', pass: 1, index: 0, group: 3, offsets });
});

test('writeBuffer copies each source as its own bytes, whatever kind came before it', () => {
  class Floats extends Float32Array {}
  class View extends DataView {}
  const bytes = new Uint8Array([1, 2, 3, 4, 5, 6, 7, 8]), buffer = bytes.buffer;
  const sources = [new Float32Array(buffer), new Uint32Array(buffer), new DataView(buffer), new Float32Array(buffer),
    new View(buffer), new Floats(buffer), new Uint8Array(buffer), buffer, new Float32Array(buffer, 4)];
  const s = new Stream();
  for (const data of sources) ops.writeBuffer(s, 1, 0, data);
  const data = decode(s.words.subarray(0, s.length), s.arena).map(c => c.data);
  assert.deepEqual(data, [...Array(8).fill([1, 2, 3, 4, 5, 6, 7, 8]), [5, 6, 7, 8]]);
});

test("a write that throws after setting its source range leaves the next write whole", () => {
  const s = new Stream();
  s.range(1, 1);
  assert.throws(() => ops.writeBuffer(s, 1, -1, new Uint32Array([1, 2])), TypeError);
  ops.writeBuffer(s, 1, 0, new Uint32Array([10, 20]));
  s.range(1, 1);
  assert.throws(() => ops.writeBuffer(s, 1, -1, new Uint32Array([1, 2])), TypeError);
  ops.writeTexture(s, { texture: { $id: 2 } }, new Uint8Array([7, 8, 9, 10]), {}, [1, 1, 1], placeholders);
  const [write, texture] = decode(s.words.subarray(0, s.length), s.arena);
  assert.deepEqual(new Uint32Array(new Uint8Array(write.data).buffer), new Uint32Array([10, 20]));
  assert.deepEqual(texture.data, [7, 8, 9, 10]);
});

test('unions take both IDL forms; sequences of the wrong length are TypeErrors (spec L17106–17227)', () => {
  const s = new Stream();
  const copy = size => ops.copyBufferToTexture(s, 1, { buffer: { $id: 2 } }, { texture: { $id: 3 } }, size, placeholders);
  copy([8, 4]);
  copy({ width: 8 });
  const decoded = decode(s.words.subarray(0, s.length), s.arena);
  assert.deepEqual(decoded.map(c => c.size), [{ width: 8, height: 4, depthOrArrayLayers: 1 }, { width: 8, height: 1, depthOrArrayLayers: 1 }]);
  assert.throws(() => copy([]), /GPUExtent3D sequence holds 1 to 3 values/);
  assert.throws(() => copy([1, 2, 3, 4]), TypeError);
  assert.throws(() => ops.setBlendConstant(s, 1, [1, 2, 3], placeholders), /GPUColor sequence holds 4 values/);
  assert.throws(() => ops.copyBufferToTexture(s, 1, { buffer: { $id: 2 } }, { texture: { $id: 3 }, origin: [0, 0, 0, 0] }, [1], placeholders), /GPUOrigin3D sequence holds at most 3/);
  assert.throws(() => ops.createComputePipeline(s, 4, 0, { layout: 'manual', compute: { module: { $id: 5 } } }, placeholders), /neither a GPUPipelineLayout nor 'auto'/);
});

test('strings cross as UTF-8; a lone surrogate becomes U+FFFD', () => {
  const s = new Stream();
  ops.insertDebugMarker(s, 1, 'a\u00e9\u4e2d\ud83d\ude00\ud800z');
  assert.equal(decode(s.words.subarray(0, s.length), s.arena)[0].label, 'a\u00e9\u4e2d\ud83d\ude00\ufffdz');
});

// A fake native side whose flushes record the commands they carried.
function native(t) {
  const flushed = [];
  flushed.crossings = 0;
  let next = 0;
  Object.assign(globalThis, {
    __lingxiaGpuAdapter: () => JSON.stringify({ features: [], limits: {}, info: {} }),
    __lingxiaGpuRequestDevice: () => JSON.stringify({ device: ++next, features: [], limits: {}, info: {} }),
    __lingxiaGpuDestroy: () => true,
    __lingxiaGpuTakeLost: () => '',
    __lingxiaGpuFlush: (id, words, byteLength, arena, arenaLength) => {
      flushed.crossings++;
      flushed.push(...decode(new Uint32Array(words.buffer, 0, byteLength / 4), arena.subarray(0, arenaLength)));
      return 0;
    },
  });
  setPageTasks(true);
  t.after(() => {
    resetGpuDevices();
    for (const key of Object.keys(globalThis)) if (key.startsWith('__lingxiaGpu')) delete globalThis[key];
  });
  return flushed;
}

async function scene(t) {
  const flushed = native(t);
  const device = await done((await done(gpu.requestAdapter())).requestDevice());
  const buffer = raw.create(device, 'createBuffer', { size: 256, usage: 0x28 });
  const layout = raw.create(device, 'createBindGroupLayout', { entries: [{ binding: 0, visibility: 1, buffer: { hasDynamicOffset: true } }] });
  const group = raw.create(device, 'createBindGroup', { layout, entries: [{ binding: 0, resource: { buffer, size: 64 } }] });
  const module = raw.create(device, 'createShaderModule', { code: '@vertex fn v() -> @builtin(position) vec4f { return vec4f(); }' });
  const pipeline = raw.create(device, 'createRenderPipeline', 0, { layout: 'auto', vertex: { module }, fragment: { module, targets: [{ format: 'bgra8unorm' }] } });
  const target = raw.create(device, 'createTexture', { size: [4, 4], format: 'bgra8unorm', usage: 0x10 });
  raw.flush(device);
  flushed.length = 0;
  flushed.crossings = 0;
  return { flushed, device, buffer, group, pipeline, target };
}

test('the hot path: real classes encode a frame, and it crosses when the task ends', async t => {
  const { flushed, device, buffer, group, pipeline, target } = await scene(t);
  assert.ok(pipeline instanceof interfaces.GPURenderPipeline);
  const encoder = device.createCommandEncoder({ label: 'frame' });
  const pass = encoder.beginRenderPass({ colorAttachments: [{ view: target, loadOp: 'clear', storeOp: 'store', clearValue: { r: 0, g: 0, b: 0, a: 1 } }] });
  pass.setPipeline(pipeline);
  pass.setBindGroup(0, group, new Uint32Array([0, 256, 512]), 1, 1);
  pass.setBindGroup(1, null);
  pass.setVertexBuffer(0, buffer);
  pass.setIndexBuffer(buffer, 'uint16', 4);
  pass.drawIndexed(3);
  pass.draw(3, 2);
  pass.end();
  device.queue.writeBuffer(buffer, 0, new Float32Array([1, 2, 3, 4]), 1, 2);
  const commands = encoder.finish();
  device.queue.submit([commands]);
  assert.equal(flushed.length, 0, 'nothing crosses before the task ends');
  gpuTaskEnd();
  assert.deepEqual(flushed.map(c => c.op), ['createCommandEncoder', 'beginRenderPass', 'setPipeline', 'setBindGroup', 'setBindGroup', 'setVertexBuffer',
    'setIndexBuffer', 'drawIndexed', 'draw', 'end', 'writeBuffer', 'finish', 'submit']);
  const at = name => flushed.find(c => c.op === name);
  assert.deepEqual(at('setBindGroup').offsets, [256]);
  assert.equal(flushed[4].group, 0, 'a null group');
  assert.deepEqual(at('drawIndexed'), { op: 'drawIndexed', pass: at('beginRenderPass').pass, indexCount: 3, instanceCount: 1, firstIndex: 0, baseVertex: 0, firstInstance: 0 });
  assert.equal(at('setIndexBuffer').format, 'uint16');
  assert.deepEqual(new Float32Array(new Uint8Array(at('writeBuffer').data).buffer), new Float32Array([2, 3]), 'elements 1 and 2');
  assert.equal(at('createCommandEncoder').descriptor.label, 'frame');
  assert.deepEqual(at('beginRenderPass').descriptor.colorAttachments[0].clearValue, { r: 0, g: 0, b: 0, a: 1 });
});

test('a task\'s queue operations cross once at its end, in the order the page made them', async t => {
  const { flushed, device, buffer } = await scene(t);
  const readback = raw.create(device, 'createBuffer', { size: 16, usage: 0x9 });
  raw.flush(device);
  flushed.length = 0;
  flushed.crossings = 0;
  const copy = () => { const e = device.createCommandEncoder(); e.copyBufferToBuffer(buffer, 0, readback, 0, 16); return e.finish(); };
  device.queue.submit([copy()]);
  device.queue.writeBuffer(buffer, 0, new Uint32Array([7, 7, 7, 7]));
  device.queue.submit([copy()]);
  readback.mapAsync(1).catch(() => {});
  assert.equal(flushed.crossings, 0, 'nothing crosses inside the task');
  gpuTaskEnd();
  assert.equal(flushed.crossings, 1);
  assert.deepEqual(flushed.map(c => c.op).filter(op => ['submit', 'writeBuffer', 'mapAsync'].includes(op)), ['submit', 'writeBuffer', 'submit', 'mapAsync']);
});

test('a task that never yields crosses as its stream fills, and destroy() sends what it queued', async t => {
  const { flushed, device, buffer } = await scene(t);
  const big = raw.create(device, 'createBuffer', { size: 1 << 16, usage: 0x8 });
  const data = new Uint8Array(1 << 16);
  for (let i = 0; i < 96; i++) {
    device.queue.writeBuffer(big, 0, data);
    device.queue.submit([device.createCommandEncoder().finish()]);
  }
  assert.equal(flushed.crossings, 1, '6 MiB in one task crosses once past the 4 MiB cap');
  assert.ok(flushed.filter(c => c.op === 'writeBuffer').length >= 64, 'what passed the cap crossed before the task ended');
  gpuTaskEnd();
  flushed.length = 0;
  device.queue.writeBuffer(buffer, 0, new Uint32Array([1]));
  device.queue.submit([device.createCommandEncoder().finish()]);
  device.destroy();
  assert.deepEqual(flushed.map(c => c.op), ['writeBuffer', 'createCommandEncoder', 'finish', 'submit']);
});

test('a consumed pass, encoder or command buffer encodes as invalid; its id is reused', async t => {
  const { flushed, device, pipeline, target } = await scene(t);
  const encoder = device.createCommandEncoder();
  const pass = encoder.beginRenderPass({ colorAttachments: [{ view: target, loadOp: 'load', storeOp: 'store' }] });
  pass.end();
  pass.setPipeline(pipeline);
  const commands = encoder.finish();
  device.queue.submit([commands]);
  device.queue.submit([commands]);
  const next = device.createCommandEncoder();
  gpuTaskEnd();
  assert.equal(flushed.find(c => c.op === 'setPipeline').pass, FOREIGN, 'use after end');
  assert.deepEqual(flushed.filter(c => c.op === 'submit').map(c => c.buffers), [[flushed.find(c => c.op === 'finish').buffer], [FOREIGN]]);
  const freed = [flushed.find(c => c.op === 'createCommandEncoder').encoder, flushed.find(c => c.op === 'beginRenderPass').pass];
  assert.ok(freed.includes(flushed.at(-1).encoder), 'a consumed id came back');
  void next;
});

test('setBindGroup with a Uint32Array range past its data is a RangeError and the pass stays usable (spec L11563)', async t => {
  const { flushed, device, group, target } = await scene(t);
  const pass = device.createCommandEncoder().beginRenderPass({ colorAttachments: [{ view: target, loadOp: 'load', storeOp: 'store' }] });
  assert.throws(() => pass.setBindGroup(0, group, new Uint32Array(2), 1, 2), RangeError);
  assert.throws(() => pass.setBindGroup(0, group, new Uint32Array(2), -1, 1), TypeError, '[EnforceRange] start');
  assert.throws(() => pass.setBindGroup(0, {}, []), TypeError, 'not a bind group');
  assert.throws(() => pass.setBindGroup(0, target, []), TypeError, 'a texture is the wrong kind');
  pass.setBindGroup(0, group, [0]);
  gpuTaskEnd();
  assert.deepEqual(flushed.filter(c => c.op === 'setBindGroup').map(c => c.offsets), [[0]]);
});

test('writeBuffer counts dataOffset and size in elements of a TypedArray, bytes otherwise (spec L14346)', async t => {
  const { device, buffer } = await scene(t);
  const write = (...args) => device.queue.writeBuffer(buffer, 0, ...args);
  const name = run => { try { run(); return 'ok'; } catch (error) { return error.name; } };
  // As CTS queue,writeBuffer:ranges: 15 elements of a byte array cannot cross, 12 from offset 3 can.
  assert.equal(name(() => write(new Uint8Array(15))), 'OperationError');
  assert.equal(name(() => write(new Uint8Array(15), 3)), 'ok');
  assert.equal(name(() => write(new Uint16Array(16), 0, 7)), 'OperationError', '14 bytes');
  assert.equal(name(() => write(new Uint16Array(16), 0, 8)), 'ok');
  assert.equal(name(() => write(new Uint16Array(16), 9, 8)), 'OperationError', 'past the data');
  assert.equal(name(() => write(new Float32Array(4), 5)), 'OperationError', 'offset past the data');
  assert.equal(name(() => write(new Float64Array(2), undefined, 2)), 'ok');
  assert.equal(name(() => write(new ArrayBuffer(16), 4, 8)), 'ok');
  assert.equal(name(() => write(new DataView(new ArrayBuffer(16)), 0, 6)), 'OperationError');
  assert.equal(name(() => write(new BigInt64Array(2), 1)), 'ok');
  assert.equal(name(() => write([1, 2, 3, 4])), 'TypeError');
  assert.equal(name(() => write(new Float32Array(4), -1)), 'TypeError');
});

test('a collected object drops its id through the stream, then the id is reused', async t => {
  const kept = await scene(t), { flushed, device } = kept;
  (() => { for (let i = 0; i < 20; i++) raw.create(device, 'createSampler', {}); })();
  for (let i = 0; i < 20; i++) { gc(); await settle(); }
  gpuTaskEnd();
  const created = flushed.filter(c => c.op === 'createSampler').map(c => c.sampler);
  const dropped = flushed.filter(c => c.op === 'drop').map(c => c.object);
  assert.equal(created.length, 20);
  // The scene's layout and module go too: nothing in JS holds them, native keeps what uses them.
  assert.deepEqual(dropped.filter(id => created.includes(id)).sort((a, b) => a - b), [...created].sort((a, b) => a - b));
  flushed.length = 0;
  raw.create(device, 'createSampler', {});
  gpuTaskEnd();
  assert.ok(dropped.includes(flushed[0].sampler), 'a freed id came back');
  assert.ok(kept.pipeline, 'the scene stays alive');
});

test('the end of a task flushes the streams it filled, once', async t => {
  const { flushed, device, target } = await scene(t);
  let pending = 0;
  globalThis.__lingxiaGpuPending = () => pending++;
  device.createCommandEncoder();
  device.createCommandEncoder();
  assert.equal(pending, 1, 'asked once per task');
  gpuTaskEnd();
  assert.deepEqual(flushed.map(c => c.op), ['createCommandEncoder', 'createCommandEncoder']);
  gpuTaskEnd();
  assert.equal(flushed.length, 2);
  device.destroy();
  device.createCommandEncoder().beginRenderPass({ colorAttachments: [{ view: target, loadOp: 'load', storeOp: 'store' }] });
  gpuTaskEnd();
  assert.equal(flushed.length, 2, 'a destroyed device sends nothing');
});

test('where native shares memory, a flush crosses as two lengths and the task end as a word', async t => {
  const memory = [], flushed = [], calls = [];
  const words = new Uint32Array(4);
  Object.assign(globalThis, {
    __lingxiaGpuWords: words,
    __lingxiaGpuAdapter: () => JSON.stringify({ features: [], limits: {}, info: {} }),
    __lingxiaGpuRequestDevice: () => JSON.stringify({ device: 3, features: [], limits: {}, info: {} }),
    __lingxiaGpuDestroy: () => true,
    __lingxiaGpuTakeLost: () => { calls.push('TakeLost'); return ''; },
    __lingxiaGpuPending: () => calls.push('Pending'),
    __lingxiaGpuShared: (id, which, bytes) => (memory[which] = new ArrayBuffer(bytes)),
    __lingxiaGpuFlushShared: (id, wordBytes, arenaBytes) => {
      flushed.push(...decode(new Uint32Array(memory[0], 0, wordBytes / 4), new Uint8Array(memory[1], 0, arenaBytes)));
      return 0;
    },
    __lingxiaGpuFlush: () => { calls.push('Flush'); return 0; },
  });
  setPageTasks(true);
  t.after(() => { resetGpuDevices(); for (const key of Object.keys(globalThis)) if (key.startsWith('__lingxiaGpu')) delete globalThis[key]; });
  const device = await done((await done(gpu.requestAdapter())).requestDevice());
  const buffer = raw.create(device, 'createBuffer', { size: 1 << 20, usage: 8 });
  assert.equal(words[0] & 1, 1, 'the task end is told through the word');
  // Past the first arena: the stream grows into new shared memory and keeps what it held.
  device.queue.writeBuffer(buffer, 0, new Float32Array(16384).fill(2));
  device.queue.submit([device.createCommandEncoder().finish()]);
  gpuTaskEnd();
  assert.deepEqual(flushed.map(c => c.op), ['createBuffer', 'writeBuffer', 'createCommandEncoder', 'finish', 'submit']);
  assert.equal(flushed[1].data.length, 65536);
  assert.equal(new Float32Array(new Uint8Array(flushed[1].data).buffer)[16383], 2);
  assert.ok(memory[1].byteLength >= 65536, 'a larger arena');
  assert.deepEqual(calls, [], 'no Flush, Pending or TakeLost call: news words are clear');
});

test('where native shares no more memory, the stream keeps its own and passes it at the flush', async t => {
  const memory = [], flushed = [];
  const words = new Uint32Array(4);
  let shares = 0;
  Object.assign(globalThis, {
    __lingxiaGpuWords: words,
    __lingxiaGpuAdapter: () => JSON.stringify({ features: [], limits: {}, info: {} }),
    __lingxiaGpuRequestDevice: () => JSON.stringify({ device: 3, features: [], limits: {}, info: {} }),
    __lingxiaGpuDestroy: () => true,
    __lingxiaGpuTakeLost: () => '',
    __lingxiaGpuPending: () => {},
    // The first words and arena only: growing past them is refused.
    __lingxiaGpuShared: (id, which, bytes) => (shares++ < 2 ? (memory[which] = new ArrayBuffer(bytes)) : null),
    __lingxiaGpuFlushShared: (id, wordBytes, arenaBytes) => {
      flushed.push(...decode(new Uint32Array(memory[0], 0, wordBytes / 4), new Uint8Array(memory[1], 0, arenaBytes)));
      return 0;
    },
    __lingxiaGpuFlush: (id, wordBytes, wordLength, arena, arenaLength) => {
      flushed.push(...decode(new Uint32Array(wordBytes.buffer, 0, wordLength / 4), new Uint8Array(arena.buffer, 0, arenaLength)));
      return 0;
    },
  });
  setPageTasks(true);
  t.after(() => { resetGpuDevices(); for (const key of Object.keys(globalThis)) if (key.startsWith('__lingxiaGpu')) delete globalThis[key]; });
  const device = await done((await done(gpu.requestAdapter())).requestDevice());
  const buffer = raw.create(device, 'createBuffer', { size: 1 << 20, usage: 8 });
  device.queue.writeBuffer(buffer, 0, new Float32Array(16384).fill(2));
  device.queue.submit([device.createCommandEncoder().finish()]);
  gpuTaskEnd();
  assert.equal(shares, 3, 'one refused growth');
  assert.deepEqual(flushed.map(c => c.op), ['createBuffer', 'writeBuffer', 'createCommandEncoder', 'finish', 'submit']);
  assert.equal(new Float32Array(new Uint8Array(flushed[1].data).buffer)[16383], 2);
  device.queue.writeBuffer(buffer, 0, new Float32Array(4).fill(3));
  gpuTaskEnd();
  assert.equal(new Float32Array(new Uint8Array(flushed[5].data).buffer)[3], 3, 'later flushes pass the stream\'s own memory');
});
