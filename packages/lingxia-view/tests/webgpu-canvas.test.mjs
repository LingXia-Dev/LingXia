// `GPUCanvasContext` against a fake native side: B9 and B10 of the synchronous-error table, one
// texture per task presented at its end, the anti-leak rule, and the globals a page sees.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, prepare, commit, dispatch, reset } from '../src/internal.js';
import { runYields, setPageTasks } from '../src/runtime/task.js';
import { gpuCanvasVisible, OffscreenCanvas } from '../src/runtime/gpu-canvas.js';
import { stateOf } from '../src/runtime/webgpu/device.js';
import { loseGpu } from '../src/runtime/webgpu/index.js';
import { gpu, gpuTaskEnd, resetGpuDevices, liveDevices, namespaces, interfaces, exposeWebGPU } from '../src/runtime/webgpu/index.js';
import { decode as decodeWire } from './support/wire.mjs';
import { decode } from './support/webgpu-decode.mjs';

const settle = () => new Promise(resolve => setImmediate(resolve));
const task = async () => { runYields(); await settle(); };
const tasks = async (n = 4) => { for (let i = 0; i < n; i++) await task(); };
async function done(promise) {
  let state = 'pending', value;
  promise.then(v => { state = 'ok'; value = v; }, e => { state = 'error'; value = e; });
  for (let i = 0; i < 100 && state === 'pending'; i++) await task();
  if (state === 'error') throw value;
  if (state === 'pending') throw Error('still pending');
  return value;
}
const thrown = run => { try { run(); return 'ok'; } catch (error) { return error.name; } };

// The native side: what the canvas asked of it, in order.
function native(t) {
  const calls = [];
  let next = 1;
  Object.assign(globalThis, {
    __lingxiaGpuAdapter: () => JSON.stringify({ features: ['core-features-and-limits'], limits: {}, info: {} }),
    __lingxiaGpuPreferredFormat: () => 'bgra8unorm',
    __lingxiaGpuRequestDevice: () => JSON.stringify({ device: next++, features: [], limits: {}, info: {} }),
    __lingxiaGpuDestroy: id => { calls.push(`destroy ${id}`); return true; },
    __lingxiaGpuTakeLost: () => '',
    __lingxiaGpuFlush: (id, words, byteLength, arena, arenaLength) => {
      for (const command of decode(new Uint32Array(words.buffer, 0, byteLength / 4), arena.subarray(0, arenaLength))) calls.push(`${command.op}`);
      return 0;
    },
    __lingxiaGpuTake: () => JSON.stringify({ done: [], errors: [] }),
    __lingxiaGpuPoll: () => 0,
    __lingxiaGpuConfigure: (device, canvas, json) => { calls.push(`configure ${device} ${canvas} ${json}`); },
    __lingxiaGpuUnconfigure: canvas => { calls.push(`unconfigure ${canvas}`); },
    __lingxiaGpuCurrentTexture: (device, canvas, id, width, height, scale) => { calls.push(`current ${canvas} ${width}x${height}@${scale}`); return 0; },
    __lingxiaGpuPresent: (device, canvas, id, slot) => { calls.push(`present ${canvas} ${slot}`); },
    __lingxiaGpuCanvasClosed: canvas => { calls.push(`closed ${canvas}`); },
  });
  setPageTasks(true);
  t.after(() => { resetGpuDevices(); for (const key of Object.keys(globalThis)) if (key.startsWith('__lingxiaGpu')) delete globalThis[key]; });
  return calls;
}

// By name: a canvas an earlier test left can be collected, and closed, at any moment.
const configured = calls => calls.find(call => call.startsWith('configure ')).split(' ')[2];

async function device() {
  const adapter = await done(gpu.requestAdapter());
  return done(adapter.requestDevice());
}

test('B9 configure takes only the canvas formats, no TRANSIENT_ATTACHMENT, no format the device lacks', async t => {
  native(t);
  const d = await device();
  const context = new OffscreenCanvas(4, 4).getContext('webgpu');
  assert.equal(thrown(() => context.configure({ device: d, format: 'rgba8unorm-srgb' })), 'TypeError');
  assert.equal(thrown(() => context.configure({ device: d, format: 'r8unorm' })), 'TypeError');
  assert.equal(thrown(() => context.configure({ device: d, format: 'bgra8unorm', usage: 0x10 | 0x20 })), 'TypeError');
  assert.equal(thrown(() => context.configure({ device: d, format: 'bgra8unorm', viewFormats: ['bc1-rgba-unorm'] })), 'TypeError');
  assert.equal(thrown(() => context.configure({ device: d, format: 'not-a-format' })), 'TypeError');
  assert.equal(thrown(() => context.configure({ format: 'bgra8unorm' })), 'TypeError');
  assert.equal(context.getConfiguration(), null, 'a configure that threw configures nothing');
  for (const format of ['bgra8unorm', 'rgba8unorm', 'rgba16float']) assert.equal(thrown(() => context.configure({ device: d, format })), 'ok');
});

test('B10 getCurrentTexture before configure or after unconfigure is an InvalidStateError', async t => {
  native(t);
  const d = await device();
  const context = new OffscreenCanvas(4, 4).getContext('webgpu');
  assert.equal(thrown(() => context.getCurrentTexture()), 'InvalidStateError');
  context.configure({ device: d, format: 'bgra8unorm' });
  assert.equal(thrown(() => context.getCurrentTexture()), 'ok');
  context.unconfigure();
  assert.equal(thrown(() => context.getCurrentTexture()), 'InvalidStateError');
});

test('an offscreen context releases its ring on unconfigure and can draw again', async t => {
  const calls = native(t);
  const config = { device: await device(), format: 'bgra8unorm' };
  const context = new OffscreenCanvas(4, 4).getContext('webgpu');
  context.configure(config);
  const first = context.getCurrentTexture();
  const encoder = config.device.createCommandEncoder();
  encoder.beginRenderPass({ colorAttachments: [{ view: first.createView(), loadOp: 'clear', storeOp: 'store' }] }).end();
  config.device.queue.submit([encoder.finish()]);
  context.unconfigure();
  context.unconfigure();
  const id = configured(calls);
  assert.deepEqual(calls.slice(-3), ['submit', `present ${id} 0`, `closed ${id}`]);
  context.configure(config);
  assert.notEqual(context.getCurrentTexture(), first);
  gpuTaskEnd();
  assert.equal(calls.at(-1), `present ${id} 0`);
});

test('collected canvas frames release their ids and an abandoned context closes its ring', { skip: !globalThis.gc }, async t => {
  const calls = native(t);
  const d = await device();
  const ids = stateOf(d).ids;
  const baseline = ids.live;
  let context = new OffscreenCanvas(4, 4).getContext('webgpu');
  context.configure({ device: d, format: 'bgra8unorm' });
  const id = configured(calls);
  const kept = context.getCurrentTexture();
  gpuTaskEnd();
  for (let i = 0; i < 2048; i++) {
    context.getCurrentTexture();
    gpuTaskEnd();
  }
  context = null;
  for (let i = 0; i < 30 && (ids.live > baseline + 1 || !calls.includes(`closed ${id}`)); i++) {
    globalThis.gc();
    await settle();
    gpuTaskEnd();
  }
  assert.equal(ids.live, baseline + 1);
  assert.equal(kept.width, 4);
  assert.equal(calls.filter(call => call === 'drop').length, 2048);
  assert.ok(calls.includes(`closed ${id}`));
});

test('a task draws one texture at the canvas size, presented once at its end', async t => {
  const calls = native(t);
  const d = await device();
  const canvas = new OffscreenCanvas(6, 3);
  const context = canvas.getContext('webgpu');
  context.configure({ device: d, format: 'bgra8unorm', alphaMode: 'premultiplied', viewFormats: ['bgra8unorm-srgb'] });
  assert.deepEqual(context.getConfiguration().viewFormats, ['bgra8unorm-srgb']);
  assert.equal(context.getConfiguration().alphaMode, 'premultiplied');
  assert.match(calls.at(-1), /^configure 1 -\d+ \{"format":"bgra8unorm","usage":16,"viewFormats":\["bgra8unorm-srgb"\],"alphaMode":"premultiplied"\}$/);
  const texture = context.getCurrentTexture();
  assert.equal(context.getCurrentTexture(), texture, 'the same texture within a task');
  assert.deepEqual([texture.width, texture.height, texture.format, texture.usage], [6, 3, 'bgra8unorm', 16]);
  const encoder = d.createCommandEncoder();
  encoder.beginRenderPass({ colorAttachments: [{ view: texture.createView(), loadOp: 'clear', storeOp: 'store' }] }).end();
  d.queue.submit([encoder.finish()]);
  gpuTaskEnd();
  const tail = calls.slice(calls.findIndex(call => call.startsWith('current')));
  assert.equal(tail.filter(call => call.startsWith('present')).length, 1);
  assert.ok(tail.indexOf('submit') < tail.findIndex(call => call.startsWith('present')), 'the task\'s commands cross before it presents');
  canvas.width = 8;
  assert.notEqual(context.getCurrentTexture(), texture, 'a new task, a new texture');
  assert.equal(context.getCurrentTexture().width, 8, 'at the canvas\'s size now');
  gpuTaskEnd();
  gpuTaskEnd();
  assert.equal(calls.filter(call => call.startsWith('present')).length, 2, 'a task that takes no texture presents nothing');
});

test('sizing an OffscreenCanvas replaces its drawing buffer: the texture of the task expires', async t => {
  const calls = native(t);
  const d = await device();
  const canvas = new OffscreenCanvas(64, 64);
  const context = canvas.getContext('webgpu');
  context.configure({ device: d, format: 'bgra8unorm' });
  const first = context.getCurrentTexture();
  canvas.width = 128;
  const second = context.getCurrentTexture();
  assert.notEqual(second, first, 'a new texture in the same task');
  assert.deepEqual([second.width, second.height], [128, 64]);
  canvas.height = 64;
  assert.notEqual(context.getCurrentTexture(), second, 'the same size still replaces it');
  gpuTaskEnd();
  const frames = calls.filter(call => /^(current|present)/.test(call)).map(call => call.split(' ')[0]);
  assert.deepEqual(frames, ['current', 'present', 'current', 'present', 'current', 'present'], 'each replaced texture expired before the next');
});

test('the anti-leak rule: an ended context destroys its device once its disposer ran, unless another canvas draws with it', async t => {
  const calls = native(t);
  globalThis.__lingxiaWarn = () => {};
  t.after(() => { delete globalThis.__lingxiaWarn; gpuCanvasVisible(false); reset(); });
  const contexts = [];
  let shown = true;
  const onContext = async event => {
    const adapter = await gpu.requestAdapter();
    const d = await adapter.requestDevice();
    event.canvas.getContext('webgpu').configure({ device: d, format: 'bgra8unorm' });
    contexts.push(d);
    return () => {};
  };
  const view = () => h('page', {}, shown ? h('canvas', { context: 'webgpu', 'aria-label': 'Game', 'data-testid': 'g', onContext }) : h('view', {}));
  const render = () => { const out = decodeWire(prepare(view, { env: {} })); commit(); return out; };
  dispatch(render().find(node => node.testId === 'g').props.onLayout, JSON.stringify({ width: 10, height: 10, minContentWidth: 0, maxContentWidth: 0, scale: 2 }));
  gpuCanvasVisible(true);
  await tasks(12);
  assert.equal(contexts.length, 1);
  assert.equal(liveDevices(), 1);
  shown = false;
  render();
  await tasks(6);
  assert.equal(liveDevices(), 0, 'the canvas closed and nothing else drew with its device');
  assert.ok(calls.includes('destroy 1'));
  assert.ok(calls.some(call => call.startsWith('unconfigure')));
  assert.ok(calls.some(call => call.startsWith('closed ')), 'the closed canvas\'s ring goes, its kept frame with it');
});

test('a canvas closed while onContext is pending leaves no device', async t => {
  native(t);
  globalThis.__lingxiaWarn = () => {};
  t.after(() => { delete globalThis.__lingxiaWarn; gpuCanvasVisible(false); reset(); });
  let shown = true, finish;
  const onContext = async event => {
    const d = await (await gpu.requestAdapter()).requestDevice();
    await new Promise(resolve => { finish = resolve; });
    event.canvas.getContext('webgpu').configure({ device: d, format: 'bgra8unorm' });
    return () => {};
  };
  const view = () => h('page', {}, shown ? h('canvas', { context: 'webgpu', 'aria-label': 'Game', 'data-testid': 'g', onContext }) : h('view', {}));
  const render = () => { const out = decodeWire(prepare(view, { env: {} })); commit(); return out; };
  dispatch(render().find(node => node.testId === 'g').props.onLayout, JSON.stringify({ width: 10, height: 10, minContentWidth: 0, maxContentWidth: 0, scale: 2 }));
  gpuCanvasVisible(true);
  await tasks(12);
  assert.equal(liveDevices(), 1);
  shown = false;
  render();
  await tasks(4);
  finish();
  await tasks(6);
  assert.equal(liveDevices(), 0, 'the late configure is released at settle');
});

test('the globals: interfaces keep their names, namespaces are frozen constants, none without native WebGPU', async t => {
  assert.equal(interfaces.GPUOutOfMemoryError.name, 'GPUOutOfMemoryError');
  assert.equal(interfaces.GPUCanvasContext.name, 'GPUCanvasContext');
  assert.ok(Object.isFrozen(namespaces.GPUBufferUsage));
  assert.equal(namespaces.GPUTextureUsage.RENDER_ATTACHMENT, 16);
  assert.equal(namespaces.GPUShaderStage.COMPUTE, 4);
  assert.equal(namespaces.GPUColorWrite.ALL, 15);
  delete globalThis.GPUBufferUsage;
  exposeWebGPU();
  assert.equal(globalThis.GPUBufferUsage, undefined, 'no native binding, no globals');
  native(t);
  exposeWebGPU();
  t.after(() => { for (const name of [...Object.keys(interfaces), ...Object.keys(namespaces)]) if (name !== 'EventTarget') delete globalThis[name]; });
  assert.equal(globalThis.GPUBufferUsage.MAP_READ, 1);
  assert.equal(thrown(() => new globalThis.GPUDevice()), 'TypeError', 'interfaces have no constructor');
  const d = await device();
  assert.ok(d instanceof globalThis.GPUDevice);
  assert.ok(d.createCommandEncoder().beginRenderPass({ colorAttachments: [] }) instanceof globalThis.GPURenderPassEncoder);
});

test('five lose-device cycles: each loss ends the context and one replacement rebuilds on one device', async t => {
  const calls = native(t);
  globalThis.__lingxiaWarn = () => {};
  t.after(() => { delete globalThis.__lingxiaWarn; gpuCanvasVisible(false); reset(); });
  let opened = 0, disposed = 0;
  const onContext = async event => {
    const d = await (await gpu.requestAdapter()).requestDevice();
    const context = event.canvas.getContext('webgpu');
    context.configure({ device: d, format: 'bgra8unorm' });
    context.getCurrentTexture();
    opened++;
    return () => { disposed++; };
  };
  const view = () => h('page', {}, h('canvas', { context: 'webgpu', 'aria-label': 'Game', 'data-testid': 'g', onContext }));
  const render = () => { const out = decodeWire(prepare(view, { env: {} })); commit(); return out; };
  dispatch(render().find(node => node.testId === 'g').props.onLayout, JSON.stringify({ width: 10, height: 10, minContentWidth: 0, maxContentWidth: 0, scale: 2 }));
  gpuCanvasVisible(true);
  await tasks(12);
  assert.equal(opened, 1);
  for (let cycle = 1; cycle <= 5; cycle++) {
    const answer = JSON.parse(loseGpu());
    assert.deepEqual(answer, { devices: 1, canvases: ['g'] }, `cycle ${cycle}`);
    await tasks(16);
    assert.equal(opened, cycle + 1, `cycle ${cycle}: one replacement`);
    assert.equal(disposed, cycle, `cycle ${cycle}: the ended context's disposer ran`);
    assert.equal(liveDevices(), 1, `cycle ${cycle}: one device`);
  }
  assert.equal(calls.filter(call => call.startsWith('configure')).length, 6);
});

test('losing one canvas\'s device ends every canvas on that device and no other', async t => {
  native(t);
  globalThis.__lingxiaWarn = () => {};
  t.after(() => { delete globalThis.__lingxiaWarn; gpuCanvasVisible(false); reset(); });
  const opened = { a: 0, b: 0, c: 0 };
  let shared = null;
  const onContext = name => async event => {
    // a and c draw with one device, b with its own.
    const d = name === 'b' ? await (await gpu.requestAdapter()).requestDevice()
      : await (shared ??= gpu.requestAdapter().then(adapter => adapter.requestDevice()));
    event.canvas.getContext('webgpu').configure({ device: d, format: 'bgra8unorm' });
    opened[name]++;
    return () => { if (name !== 'b') shared = null; };
  };
  const canvas = (name, label) => h('canvas', { context: 'webgpu', 'aria-label': label, ...(name === 'c' ? {} : { 'data-testid': name }), onContext: onContext(name) });
  const view = () => h('page', {}, canvas('a', 'A'), canvas('b', 'B'), canvas('c', 'Sea'));
  const nodes = decodeWire(prepare(view, { env: {} })); commit();
  const canvases = nodes.filter(node => node.props.onContext !== undefined || node.props.canvasDrawing !== undefined);
  for (const node of canvases) dispatch(node.props.onLayout, JSON.stringify({ width: 10, height: 10, minContentWidth: 0, maxContentWidth: 0, scale: 2 }));
  gpuCanvasVisible(true);
  await tasks(16);
  assert.deepEqual(opened, { a: 1, b: 1, c: 1 });
  assert.equal(liveDevices(), 2);
  const idOf = name => nodes.find(node => node.testId === name).props.canvasDrawing;
  assert.deepEqual(JSON.parse(loseGpu(undefined, idOf('a'))), { devices: 1, canvases: ['a', 'Sea'] }, 'named by data-testid, else aria-label');
  await tasks(20);
  assert.deepEqual(opened, { a: 2, b: 1, c: 2 }, 'b draws on');
  assert.equal(liveDevices(), 2);
  assert.match(JSON.parse(loseGpu(undefined, 999)).error, /^E_INVALID_ARG/);
});

for (const cause of ['lose-device', 'a fault']) {
  test(`after a loss by ${cause} the canvas stays configured: the page draws on without a throw, then its disposer runs and one replacement opens`, async t => {
    const calls = native(t);
    let fault = null;
    globalThis.__lingxiaGpuTakeLost = () => (fault ? JSON.stringify([fault]) : '');
    const flush = globalThis.__lingxiaGpuFlush;
    globalThis.__lingxiaGpuFlush = (...args) => flush(...args) || (fault ? 1 : 0);
    globalThis.__lingxiaWarn = () => {};
    t.after(() => { delete globalThis.__lingxiaWarn; gpuCanvasVisible(false); reset(); });
    const log = [], contexts = [];
    const onContext = async event => {
      const d = await (await gpu.requestAdapter()).requestDevice();
      const n = contexts.length;
      d.lost.then(info => log.push(`lost ${n} ${info.reason}`));
      const context = event.canvas.getContext('webgpu');
      context.configure({ device: d, format: 'bgra8unorm' });
      const own = { d, context, running: true };
      contexts.push(own);
      log.push(`open ${n}`);
      return () => { own.running = false; log.push(`dispose ${n}`); };
    };
    // What three and Pixi do every frame, until their disposer stops them.
    const frame = () => {
      const { d, context, running } = contexts.at(-1);
      if (!running) return;
      const encoder = d.createCommandEncoder();
      encoder.beginRenderPass({ colorAttachments: [{ view: context.getCurrentTexture().createView(), loadOp: 'clear', storeOp: 'store' }] }).end();
      d.queue.submit([encoder.finish()]);
      gpuTaskEnd();
    };
    const view = () => h('page', {}, h('canvas', { context: 'webgpu', 'aria-label': 'Game', 'data-testid': 'g', onContext }));
    const render = () => { const out = decodeWire(prepare(view, { env: {} })); commit(); return out; };
    dispatch(render().find(node => node.testId === 'g').props.onLayout, JSON.stringify({ width: 10, height: 10, minContentWidth: 0, maxContentWidth: 0, scale: 2 }));
    gpuCanvasVisible(true);
    await tasks(12);
    frame();
    const lost = contexts[0];
    if (cause === 'lose-device') loseGpu();
    else { fault = [1, 'the driver reset']; frame(); }
    const drawn = calls.filter(call => call.startsWith('current')).length;
    for (let i = 0; i < 16; i++) {
      // The old context's frames until its disposer runs, the replacement's after.
      const { context, running } = contexts.at(-1);
      assert.equal(thrown(frame), 'ok', `frame ${i}`);
      if (running) assert.ok(context.getConfiguration(), `frame ${i}: configured`);
      await task();
    }
    assert.deepEqual(log, ['open 0', 'lost 0 unknown', 'dispose 0', 'open 1'], 'lost resolves, the disposer runs, one replacement opens');
    assert.equal(lost.context.getConfiguration(), null, 'the disposed context is unconfigured');
    assert.equal(liveDevices(), 1);
    assert.ok(calls.filter(call => call.startsWith('current')).length > drawn, 'the replacement draws');
  });
}

test('getCurrentTexture avoids mid-frame flush without error scopes and never reuses un-flushed ids', async t => {
  const calls = native(t);
  let flushes = 0;
  const adoptedIds = [];
  const origFlush = globalThis.__lingxiaGpuFlush;
  globalThis.__lingxiaGpuFlush = (...args) => { flushes++; return origFlush(...args); };
  const origCurrent = globalThis.__lingxiaGpuCurrentTexture;
  globalThis.__lingxiaGpuCurrentTexture = (device, canvas, id, width, height, scale) => {
    adoptedIds.push(id);
    return origCurrent(device, canvas, id, width, height, scale);
  };
  const d = await device();
  const context = new OffscreenCanvas(4, 4).getContext('webgpu');
  context.configure({ device: d, format: 'bgra8unorm' });
  flushes = 0;

  // Frame 1: offscreen submit before getCurrentTexture (like shadow pass -> post/canvas pass).
  const enc1 = d.createCommandEncoder();
  const cb1 = enc1.finish();
  d.queue.submit([cb1]);
  assert.equal(flushes, 0, 'first submit stays buffered');
  const tex1 = context.getCurrentTexture();
  assert.equal(flushes, 0, 'getCurrentTexture does not flush mid-frame without an error scope');
  assert.ok(adoptedIds[0] > 2, 'adopted canvas texture id does not collide with un-flushed retired encoder/cb ids');
  const enc2 = d.createCommandEncoder();
  enc2.beginRenderPass({ colorAttachments: [{ view: tex1.createView(), loadOp: 'clear', storeOp: 'store' }] }).end();
  d.queue.submit([enc2.finish()]);
  gpuTaskEnd();
  assert.equal(flushes, 1, 'entire multi-pass frame crosses in a single flush');

  // Frame 2: after flush committed retired ids, getCurrentTexture reuses an already-flushed id.
  flushes = 0;
  const highWater = stateOf(d).ids.live;
  context.getCurrentTexture();
  assert.ok(adoptedIds[1] < adoptedIds[0] + 4, 'retired ids become reusable after flush');
  assert.equal(stateOf(d).ids.live, highWater + 1);
  gpuTaskEnd();

  // With an active error scope, getCurrentTexture flushes first so the scope is active on native.
  flushes = 0;
  d.pushErrorScope('validation');
  context.getCurrentTexture();
  assert.equal(flushes, 1, 'active error scope triggers flush before getCurrentTexture');
  assert.ok(calls.lastIndexOf('pushErrorScope') < calls.findLastIndex(c => c.startsWith('current')));
  d.popErrorScope();
  gpuTaskEnd();
});
