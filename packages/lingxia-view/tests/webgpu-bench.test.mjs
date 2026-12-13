// The bench frame (500 draws × 8 calls) under Node: the binding allocates nothing per call, so a
// frame's garbage is the three objects the spec returns, and the heap does not grow.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { setFlagsFromString } from 'node:v8';
import { runInNewContext } from 'node:vm';
import { PerformanceObserver, constants } from 'node:perf_hooks';
import { runYields, setPageTasks } from '../src/runtime/task.js';
import { gpu, raw, resetGpuDevices } from '../src/runtime/webgpu/index.js';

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

test('a 500-draw frame retains nothing and makes no garbage per call', async t => {
  let flushedBytes = 0;
  Object.assign(globalThis, {
    __lingxiaGpuAdapter: () => JSON.stringify({ features: [], limits: {}, info: {} }),
    __lingxiaGpuRequestDevice: () => JSON.stringify({ device: 1, features: [], limits: {}, info: {} }),
    __lingxiaGpuDestroy: () => true,
    __lingxiaGpuFlush: (id, words, byteLength, arena, arenaLength) => { flushedBytes += byteLength + arenaLength; return 0; },
  });
  setPageTasks(true);
  t.after(() => { resetGpuDevices(); for (const key of Object.keys(globalThis)) if (key.startsWith('__lingxiaGpu')) delete globalThis[key]; });
  const device = await done((await done(gpu.requestAdapter())).requestDevice());
  const buffer = raw.create(device, 'createBuffer', { size: 4096, usage: 0x68 });
  const layout = raw.create(device, 'createBindGroupLayout', { entries: [{ binding: 0, visibility: 3, buffer: {} }] });
  const group = raw.create(device, 'createBindGroup', { layout, entries: [{ binding: 0, resource: { buffer, size: 256 } }] });
  const module = raw.create(device, 'createShaderModule', { code: '' });
  const pipeline = raw.create(device, 'createRenderPipeline', 0, { layout: 'auto', vertex: { module }, fragment: { module, targets: [{ format: 'bgra8unorm' }] } });
  const view = raw.create(device, 'createView', raw.create(device, 'createTexture', { size: [4, 4], format: 'bgra8unorm', usage: 0x10 }), {});
  const pass = { colorAttachments: [{ view, loadOp: 'clear', storeOp: 'store', clearValue: { r: 0, g: 0, b: 0, a: 1 } }] };
  const data = new Float32Array(16), list = [null];
  const frame = () => {
    const encoder = device.createCommandEncoder();
    const p = encoder.beginRenderPass(pass);
    for (let i = 0; i < 500; i++) {
      p.setPipeline(pipeline);
      p.setBindGroup(0, group);
      p.setBindGroup(1, group);
      p.setVertexBuffer(0, buffer);
      p.setVertexBuffer(1, buffer);
      p.setIndexBuffer(buffer, 'uint16');
      p.drawIndexed(36);
      device.queue.writeBuffer(buffer, 0, data);
    }
    p.end();
    list[0] = encoder.finish();
    device.queue.submit(list);
  };
  for (let i = 0; i < 1000; i++) frame();
  gc(); await settle(); gc();
  const before = process.memoryUsage().heapUsed;
  let minor = 0;
  const observer = new PerformanceObserver(entries => {
    for (const entry of entries.getEntries()) if (entry.detail?.kind === constants.NODE_PERFORMANCE_GC_MINOR) minor++;
  });
  observer.observe({ entryTypes: ['gc'] });
  const started = performance.now();
  for (let i = 0; i < 10000; i++) frame();
  const perFrame = (performance.now() - started) / 10000;
  await settle();
  observer.disconnect();
  gc(); await settle(); gc();
  const growth = process.memoryUsage().heapUsed - before;
  t.diagnostic(`Node: ${perFrame.toFixed(3)} ms a frame, ${minor} minor collections over 10,000 frames, heap growth ${growth} B, ${(flushedBytes / 11000 / 1024).toFixed(1)} KiB a frame`);
  assert.ok(growth < 256 * 1024, `the heap grew ${growth} B over 10,000 frames`);
  // About 4,500 calls a frame: one small object each would be 45 M objects, hundreds of collections.
  assert.ok(minor < 60, `${minor} minor collections over 10,000 frames`);
});
