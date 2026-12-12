// 2D OffscreenCanvas: member parity with `<canvas>`, context-type rules, width/height reset,
// batching and flush points, quota/limit errors, transferToImageBitmap, convertToBlob, and
// copyExternalImageToTexture integration.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { record, createRecorder, OP, ImageData } from '../src/runtime/canvas.js';
import { OffscreenCanvas } from '../src/runtime/gpu-canvas.js';
import { OffscreenCanvasRenderingContext2D, offscreen2dTaskEnd, offscreen2dEncoded, resetOffscreen2dNatives } from '../src/runtime/offscreen-canvas-2d.js';
import { ImageBitmap } from '../src/runtime/image-bitmap.js';
import { gpu, resetGpuDevices, gpuTaskEnd } from '../src/runtime/webgpu/index.js';
import { runYields, setPageTasks } from '../src/runtime/task.js';
import { runTimers } from '../src/runtime/timers.js';
import { decode } from './support/webgpu-decode.mjs';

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
const thrown = run => { try { run(); return 'ok'; } catch (error) { return error.name; } };
const rejected = promise => promise.then(() => 'ok', error => error.name);

function mockOffscreen2d(t, { budget = 256 * 1024 * 1024 } = {}) {
  resetOffscreen2dNatives();
  const canvases = new Map(), flushes = [], resizes = [], encodes = [], transfers = [];
  let nextId = 0, nextBitmap = 100, bytes = 0;
  const alloc = (w, h) => {
    const need = w * h * 4;
    if (bytes + need > budget) return { error: 'QuotaExceededError', message: 'past the 256 MiB budget' };
    bytes += need;
    return { bitmapId: ++nextBitmap, bytes: need };
  };
  Object.assign(globalThis, {
    __lingxiaOffscreen2dCreate: (w, h, alpha) => {
      let bitmapId = 0, size = 0;
      if (w > 0 && h > 0) {
        const a = alloc(w, h);
        if (a.error) return JSON.stringify(a);
        bitmapId = a.bitmapId; size = a.bytes;
      }
      const id = ++nextId;
      canvases.set(id, { width: w, height: h, alpha, bitmapId, bytes: size });
      return JSON.stringify({ id });
    },
    __lingxiaOffscreen2dResize: (id, w, h) => {
      const c = canvases.get(id);
      if (!c) return JSON.stringify({});
      const need = w * h * 4;
      if (bytes - c.bytes + need > budget) return JSON.stringify({ error: 'QuotaExceededError', message: 'past the 256 MiB budget' });
      bytes = bytes - c.bytes + need;
      c.width = w; c.height = h; c.bytes = need;
      c.bitmapId = need > 0 ? ++nextBitmap : 0;
      resizes.push({ id, width: w, height: h });
      return JSON.stringify({});
    },
    __lingxiaOffscreen2dFlush: (id, ops, styles, texts, pixels) => {
      flushes.push({ id, opsLen: ops.length, styles: [...styles], texts: [...texts], pixels: pixels.length });
      return JSON.stringify({});
    },
    __lingxiaOffscreen2dGetImageData: (id, sx, sy, sw, sh) => new Uint8Array(sw * sh * 4),
    __lingxiaOffscreen2dTransfer: id => {
      const c = canvases.get(id);
      transfers.push(id);
      const bmpId = c.bitmapId || ++nextBitmap;
      c.bitmapId = 0;
      return JSON.stringify({ id: bmpId, width: c.width, height: c.height });
    },
    __lingxiaOffscreen2dBitmap: id => canvases.get(id)?.bitmapId ?? 0,
    __lingxiaOffscreen2dEncode: (id, w, h, type, quality) => {
      const job = encodes.length + 1;
      encodes.push({ job, id, w, h, type, quality });
      return JSON.stringify({ job });
    },
    __lingxiaOffscreen2dClose: id => {
      const c = canvases.get(id);
      if (c) { bytes -= c.bytes; canvases.delete(id); }
    },
  });
  t.after(() => {
    offscreen2dTaskEnd();
    resetOffscreen2dNatives();
    for (const k of ['__lingxiaOffscreen2dCreate', '__lingxiaOffscreen2dResize', '__lingxiaOffscreen2dFlush',
      '__lingxiaOffscreen2dGetImageData', '__lingxiaOffscreen2dTransfer', '__lingxiaOffscreen2dBitmap',
      '__lingxiaOffscreen2dEncode', '__lingxiaOffscreen2dClose']) delete globalThis[k];
  });
  return { canvases, flushes, resizes, encodes, transfers, bytes: () => bytes };
}

test('OffscreenCanvasRenderingContext2D has the exact <canvas> member set plus canvas, commit and getImageData', t => {
  mockOffscreen2d(t);
  let canvasKeys;
  record(ctx => { canvasKeys = Object.getOwnPropertyNames(ctx).sort(); });
  const canvas = new OffscreenCanvas(32, 32);
  const ctx = canvas.getContext('2d');
  assert.ok(ctx instanceof OffscreenCanvasRenderingContext2D);
  assert.equal(thrown(() => new OffscreenCanvasRenderingContext2D()), 'TypeError');
  const offscreenKeys = Object.getOwnPropertyNames(ctx).sort();
  const expected = [...new Set([...canvasKeys, 'canvas', 'commit', 'getImageData'])].sort();
  assert.deepEqual(offscreenKeys, expected);
  assert.equal(ctx.canvas, canvas);
  assert.equal(ctx.commit(), undefined);
  assert.equal(ctx.fillStyle, '#000000');
  assert.equal(ctx.strokeStyle, '#000000');
  assert.equal(ctx.font, '10px sans-serif');
});

test('missing native bindings throw NotSupportedError instead of silently falling back', async t => {
  resetOffscreen2dNatives();
  t.after(() => resetOffscreen2dNatives());
  const c = new OffscreenCanvas(16, 16);
  assert.equal(thrown(() => c.getContext('2d')), 'NotSupportedError');
  assert.equal(await rejected(c.convertToBlob()), 'NotSupportedError');
});

test('OffscreenCanvas 2D takes CSS colors only and rejects theme tokens with TypeError', t => {
  mockOffscreen2d(t);
  const ctx = new OffscreenCanvas(16, 16).getContext('2d');
  ctx.fillStyle = 'red';
  assert.equal(ctx.fillStyle, '#ff0000');
  ctx.fillStyle = 'rgba(10, 20, 30, 0.5)';
  ctx.strokeStyle = 'currentColor';
  assert.equal(ctx.strokeStyle, '#000000', 'no element: currentColor is opaque black');
  assert.throws(() => { ctx.fillStyle = 'accent'; }, { name: 'TypeError', message: /accent/ });
  assert.throws(() => { ctx.strokeStyle = 'app.brand'; }, { name: 'TypeError', message: /app\.brand/ });
  assert.throws(() => { ctx.shadowColor = 'light-dark(#ffffff, #000000)'; }, { name: 'TypeError', message: /light-dark/ });
  const grad = ctx.createLinearGradient(0, 0, 10, 0);
  assert.throws(() => grad.addColorStop(0, 'accent'), { name: 'TypeError', message: /accent/ });
});

test('a two-task draw flushes twice to the same canvas id', t => {
  const { canvases, flushes } = mockOffscreen2d(t);
  const c = new OffscreenCanvas(32, 32);
  const ctx = c.getContext('2d');
  ctx.fillStyle = '#ff0000';
  ctx.fillRect(0, 0, 16, 32);
  offscreen2dTaskEnd();

  ctx.fillStyle = '#0000ff';
  ctx.fillRect(16, 0, 16, 32);
  offscreen2dTaskEnd();

  assert.equal(canvases.size, 1);
  assert.equal(flushes.length, 2);
  assert.deepEqual(flushes.map(f => f.id), [1, 1]);
});

test('the recorder stream after take() re-emits an active clip, and drops it after restore()', () => {
  const rec = createRecorder({ defaultPaint: '#000000' });
  rec.ctx.save();
  rec.ctx.beginPath();
  rec.ctx.rect(0, 0, 10, 10);
  rec.ctx.clip();
  const batch1 = rec.take();
  assert.ok(batch1.ops.includes(OP.CLIP));

  // Next batch while still clipped must re-emit SAVE + PATH + CLIP_PATH before FILL_RECT.
  rec.ctx.fillRect(0, 0, 20, 20);
  const batch2 = rec.take();
  assert.ok(batch2.ops.includes(OP.SAVE), 're-emits SAVE for open save stack');
  assert.ok(batch2.ops.includes(OP.PATH), 're-emits clip path');
  assert.ok(batch2.ops.includes(OP.CLIP_PATH), 're-emits CLIP_PATH');
  assert.ok(batch2.ops.includes(OP.FILL_RECT));

  // After restore(), the next batch has no active clip.
  rec.ctx.restore();
  rec.ctx.fillRect(0, 0, 20, 20);
  const batch3 = rec.take();
  assert.ok(!batch3.ops.includes(OP.CLIP_PATH), 'no clip after restore');
  assert.ok(batch3.ops.includes(OP.FILL_RECT));
});

test('a canvas keeps one context type for life; asking for another returns null', t => {
  mockOffscreen2d(t);
  const warnings = [];
  globalThis.__lingxiaWarn = msg => warnings.push(msg);
  t.after(() => { delete globalThis.__lingxiaWarn; });

  const c2d = new OffscreenCanvas(16, 16);
  const ctx2d = c2d.getContext('2d', { alpha: true, willReadFrequently: true });
  assert.ok(ctx2d instanceof OffscreenCanvasRenderingContext2D);
  assert.equal(c2d.getContext('2d'), ctx2d, 'same 2D context returned on repeat');
  assert.equal(c2d.getContext('webgpu'), null, 'webgpu refused after 2d');
  assert.equal(c2d.getContext('webgl'), null);
  assert.equal(c2d.getContext('webgl2'), null);

  const cgpu = new OffscreenCanvas(16, 16);
  const ctxGpu = cgpu.getContext('webgpu');
  assert.equal(ctxGpu?.constructor.name, 'GPUCanvasContext');
  assert.equal(cgpu.getContext('webgpu'), ctxGpu, 'same WebGPU context returned on repeat');
  assert.equal(cgpu.getContext('2d'), null, '2d refused after webgpu');
  assert.ok(warnings.length >= 1, 'webgl warned');
});

test('setting width or height resets the bitmap, resets 2D context state, and discards un-flushed ops', t => {
  const { flushes, resizes } = mockOffscreen2d(t);
  const canvas = new OffscreenCanvas(20, 10);
  const ctx = canvas.getContext('2d');
  ctx.fillStyle = '#ff0000';
  ctx.translate(5, 7);
  ctx.save();
  ctx.fillRect(0, 0, 10, 10);
  assert.equal(flushes.length, 0, 'draw did not cross natively yet');

  canvas.width = 40;
  assert.equal(canvas.width, 40);
  assert.equal(canvas.height, 10);
  assert.equal(ctx.fillStyle, '#000000', 'fillStyle reset');
  assert.equal(ctx.getTransform().isIdentity, true, 'transform reset');
  assert.deepEqual(resizes, [{ id: 1, width: 40, height: 10 }]);

  offscreen2dTaskEnd();
  assert.equal(flushes.length, 0, 'un-flushed ops before resize were discarded');

  canvas.height = 10; // same height still resets
  assert.equal(resizes.length, 2);
});

test('limits (4096 px per side, 12 MP) and 256 MiB quota throw on create and resize', t => {
  mockOffscreen2d(t, { budget: 1024 });
  assert.equal(thrown(() => new OffscreenCanvas(4097, 1).getContext('2d')), 'InvalidStateError');
  assert.equal(thrown(() => new OffscreenCanvas(1, 4097).getContext('2d')), 'InvalidStateError');
  assert.equal(thrown(() => new OffscreenCanvas(4000, 3001).getContext('2d')), 'InvalidStateError');

  const ok = new OffscreenCanvas(16, 16); // 1024 bytes, fits budget
  const ctx = ok.getContext('2d');
  assert.ok(ctx);

  const over = new OffscreenCanvas(1, 1); // +4 bytes > 1024 budget
  assert.equal(thrown(() => over.getContext('2d')), 'QuotaExceededError');

  // Resizing past budget throws QuotaExceededError and preserves previous width.
  assert.equal(thrown(() => { ok.width = 17; }), 'QuotaExceededError');
  assert.equal(ok.width, 16);
});

test('convertToBlob enforces type, size, and WebGPU rules, and flushes pending draws first', async t => {
  const { flushes, encodes } = mockOffscreen2d(t);
  const canvas = new OffscreenCanvas(8, 8);
  const ctx = canvas.getContext('2d');
  ctx.fillStyle = '#00ff00';
  ctx.fillRect(0, 0, 8, 8);
  assert.equal(flushes.length, 0);

  const pngPromise = canvas.convertToBlob();
  assert.equal(flushes.length, 1, 'convertToBlob flushed pending ops');
  assert.equal(encodes[0].type, 'image/png');
  offscreen2dEncoded(encodes[0].job, new Uint8Array([0x89, 0x50, 0x4e, 0x47]));
  const png = await pngPromise;
  assert.equal(png.type, 'image/png');

  const jpgPromise = canvas.convertToBlob({ type: 'image/jpeg', quality: 0.75 });
  assert.equal(encodes[1].quality, 0.75);
  offscreen2dEncoded(encodes[1].job, new Uint8Array([0xff, 0xd8, 0xff]));
  const jpg = await jpgPromise;
  assert.equal(jpg.type, 'image/jpeg');

  assert.equal(await rejected(canvas.convertToBlob({ type: 'image/webp' })), 'NotSupportedError');
  assert.equal(await rejected(canvas.convertToBlob({ type: 'image/bmp' })), 'NotSupportedError');

  const empty = new OffscreenCanvas(0, 8);
  assert.equal(await rejected(empty.convertToBlob()), 'IndexSizeError');

  const gpuCanvas = new OffscreenCanvas(8, 8);
  gpuCanvas.getContext('webgpu');
  assert.equal(await rejected(gpuCanvas.convertToBlob()), 'NotSupportedError');
});

test('draws batch until task end, getImageData, transferToImageBitmap, or copyExternalImageToTexture', async t => {
  const { flushes, transfers } = mockOffscreen2d(t);
  const canvas = new OffscreenCanvas(16, 16);
  const ctx = canvas.getContext('2d');
  ctx.fillStyle = '#112233';
  ctx.fillRect(0, 0, 4, 4);
  ctx.fillRect(4, 4, 4, 4);
  ctx.fillText('hi', 1, 10);
  assert.equal(flushes.length, 0, 'multiple draws do not cross individually');

  offscreen2dTaskEnd();
  assert.equal(flushes.length, 1, 'one crossing at task end');

  ctx.fillRect(0, 0, 2, 2);
  const img = ctx.getImageData(0, 0, 4, 4);
  assert.ok(img instanceof ImageData);
  assert.equal(flushes.length, 2, 'getImageData flushed first');

  ctx.fillRect(2, 2, 2, 2);
  const bmp = canvas.transferToImageBitmap();
  assert.ok(bmp instanceof ImageBitmap);
  assert.equal(flushes.length, 3, 'transferToImageBitmap flushed first');
  assert.deepEqual(transfers, [1]);

  assert.equal(thrown(() => new OffscreenCanvas(0, 4).transferToImageBitmap()), 'InvalidStateError');
  assert.equal(thrown(() => new OffscreenCanvas(4, 4).transferToImageBitmap()), 'InvalidStateError');
});

test('copyExternalImageToTexture flushes a 2D OffscreenCanvas and passes its bitmap id', async t => {
  const { flushes, canvases } = mockOffscreen2d(t);
  const gpuFlushes = [];
  Object.assign(globalThis, {
    __lingxiaGpuAdapter: () => JSON.stringify({ features: ['core-features-and-limits'], limits: {}, info: {} }),
    __lingxiaGpuRequestDevice: request => JSON.stringify({ device: 1, features: JSON.parse(request).features, limits: {}, info: {} }),
    __lingxiaGpuDestroy: () => true,
    __lingxiaGpuTakeLost: () => '',
    __lingxiaGpuFlush: (id, words, byteLength, arena, arenaLength) => {
      gpuFlushes.push(...decode(new Uint32Array(words.buffer, 0, byteLength / 4), arena.subarray(0, arenaLength)));
      return 0;
    },
    __lingxiaGpuTake: () => JSON.stringify({ done: [], errors: [] }),
    __lingxiaGpuPoll: () => 0,
  });
  setPageTasks(true);
  t.after(() => {
    resetGpuDevices();
    for (const k of Object.keys(globalThis)) if (k.startsWith('__lingxiaGpu')) delete globalThis[k];
  });

  const adapter = await done(gpu.requestAdapter());
  const device = await done(adapter.requestDevice());
  const tex = device.createTexture({ size: [8, 8], format: 'rgba8unorm', usage: 0x08 | 0x10 });

  const c2d = new OffscreenCanvas(8, 8);
  const ctx = c2d.getContext('2d');
  ctx.fillStyle = '#ff0000';
  ctx.fillRect(0, 0, 8, 8);
  assert.equal(flushes.length, 0);

  gpuFlushes.length = 0;
  device.queue.copyExternalImageToTexture({ source: c2d }, { texture: tex }, [8, 8]);
  assert.equal(flushes.length, 1, 'copyExternalImageToTexture flushed 2D ops first');
  const copyCmd = gpuFlushes.find(c => c.op === 'copyExternalImageToTexture');
  assert.equal(copyCmd.bitmap, canvases.get(1).bitmapId);

  // Zero-size and WebGPU canvas rules still hold.
  assert.equal(thrown(() => device.queue.copyExternalImageToTexture({ source: new OffscreenCanvas(0, 8) }, { texture: tex }, [0, 0])), 'InvalidStateError');
  const cgpu = new OffscreenCanvas(8, 8);
  cgpu.getContext('webgpu');
  assert.equal(thrown(() => device.queue.copyExternalImageToTexture({ source: cgpu }, { texture: tex }, [8, 8])), 'NotSupportedError');
});

test('a canvas with no context composites as transparent black: nothing over, a cleared rectangle under copy', t => {
  const { flushes } = mockOffscreen2d(t);
  const empty = new OffscreenCanvas(4, 4);
  const over = new OffscreenCanvas(8, 8).getContext('2d');
  over.drawImage(empty, 0, 0);
  offscreen2dTaskEnd();
  assert.equal(flushes.length, 0, 'source-over: nothing to draw');
  const copy = new OffscreenCanvas(8, 8).getContext('2d');
  copy.globalCompositeOperation = 'copy';
  copy.drawImage(empty, 2, 2);
  assert.equal(copy.fillStyle, '#000000', 'the fill it used is not left behind');
  offscreen2dTaskEnd();
  assert.equal(flushes.length, 1);
  assert.ok(flushes[0].opsLen > 0, 'copy: the destination rectangle is drawn transparent');
});

test('a canvas source flushes before it is held, itself included; one with no context draws nothing, a WebGPU one throws', t => {
  const { canvases, flushes } = mockOffscreen2d(t);
  const holds = [], released = [];
  globalThis.__lingxiaBitmapHold = (id, pinned) => { holds.push([id, pinned]); return holds.length; };
  globalThis.__lingxiaBitmapRelease = token => released.push(token);
  t.after(() => { delete globalThis.__lingxiaBitmapHold; delete globalThis.__lingxiaBitmapRelease; });
  const source = new OffscreenCanvas(4, 4), s = source.getContext('2d');
  const target = new OffscreenCanvas(8, 8), d = target.getContext('2d');
  s.fillRect(0, 0, 4, 4);
  d.drawImage(source, 0, 0);
  assert.deepEqual(flushes.map(f => f.id), [1], 'the source flushed at the call');
  assert.deepEqual(holds, [[canvases.get(1).bitmapId, false]]);
  d.fillRect(0, 0, 1, 1);
  d.drawImage(target, 4, 0);
  assert.deepEqual(flushes.map(f => f.id), [1, 2], 'a canvas drawing itself flushes what came before');
  assert.deepEqual(holds.at(-1), [canvases.get(2).bitmapId, false]);
  d.drawImage(new OffscreenCanvas(4, 4), 0, 0);
  assert.equal(holds.length, 2, 'a canvas with no context holds nothing');
  const gpu = new OffscreenCanvas(4, 4); gpu.getContext('webgpu');
  assert.equal(thrown(() => d.drawImage(gpu, 0, 0)), 'NotSupportedError');
  assert.equal(thrown(() => d.drawImage(new OffscreenCanvas(4, 0), 0, 0)), 'InvalidStateError');
  target.width = 16;
  assert.deepEqual(released, [2], 'a resize discards the stream and releases what it held');
});
