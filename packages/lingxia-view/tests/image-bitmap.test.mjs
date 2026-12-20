// createImageBitmap, ImageBitmap and copyExternalImageToTexture against a fake native side: what
// crosses, what the page is told, and the errors the standards name.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { runYields, setPageTasks } from '../src/runtime/task.js';
import { runTimers } from '../src/runtime/timers.js';
import { ImageBitmap, createImageBitmap, bitmapDone } from '../src/runtime/image-bitmap.js';
import { ImageData } from '../src/runtime/canvas.js';
import { OffscreenCanvas } from '../src/runtime/gpu-canvas.js';
import { gpu, resetGpuDevices, gpuTaskEnd } from '../src/runtime/webgpu/index.js';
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
const name = promise => done(promise).then(() => 'ok', error => error.name);
const thrown = run => { try { run(); return 'ok'; } catch (error) { return error.name; } };

// Bitmap ids across the file: a bitmap a test leaves open is closed when it is collected, which
// can be during a later test, so no two tests share an id.
let lastId = 0;

// Native bitmaps: made from pixels or another bitmap, decoded on request, closed by id. `made`
// lists this test's ids in order; `closed` records only those, not another test's collected ones.
function natives(t, { budget = Infinity } = {}) {
  const bitmaps = new Map(), decodes = [], closed = [], made = [];
  let bytes = 0;
  const make = (width, height) => {
    if (bytes + width * height * 4 > budget) return { error: 'QuotaExceededError', message: 'past the 256 MiB budget' };
    bytes += width * height * 4;
    const id = ++lastId;
    bitmaps.set(id, { width, height });
    made.push(id);
    return { id, width, height };
  };
  Object.assign(globalThis, {
    __lingxiaBitmapMake: (source, pixels, width, height, shape) => {
      const { crop, resize } = JSON.parse(shape);
      const from = source ? bitmaps.get(source) : { width, height };
      if (!from) return JSON.stringify({ error: 'InvalidStateError', message: 'the ImageBitmap is closed' });
      if (!source) assert.equal(pixels.length, width * height * 4);
      const [w, h] = resize ?? (crop ? crop.slice(2) : [from.width, from.height]);
      return JSON.stringify(make(w, h));
    },
    __lingxiaBitmapDecode: (bytes, shape) => { decodes.push({ bytes: [...bytes], shape: JSON.parse(shape) }); return decodes.length; },
    __lingxiaBitmapClose: id => {
      if (!made.includes(id)) return;
      closed.push(id);
      bitmaps.delete(id);
    },
  });
  setPageTasks(true);
  t.after(() => { for (const key of ['__lingxiaBitmapMake', '__lingxiaBitmapDecode', '__lingxiaBitmapClose']) delete globalThis[key]; });
  return { bitmaps, decodes, closed, made, make };
}

test('ImageBitmap has no public constructor', () => {
  assert.equal(thrown(() => new ImageBitmap()), 'TypeError');
});

test('an ImageData copies at the call; close() frees it natively and reads as 0 × 0', async t => {
  const { closed, made } = natives(t);
  const bitmap = await done(createImageBitmap(new ImageData(3, 2)));
  assert.ok(bitmap instanceof ImageBitmap);
  assert.deepEqual([bitmap.width, bitmap.height], [3, 2]);
  bitmap.close();
  bitmap.close();
  assert.deepEqual(closed, made);
  assert.deepEqual([bitmap.width, bitmap.height], [0, 0]);
  assert.equal(await name(createImageBitmap(bitmap)), 'InvalidStateError');
});

test('a Blob decodes natively with its crop, resize and flip, and resolves when native says', async t => {
  const { decodes, make } = natives(t);
  const answer = createImageBitmap(new Blob([new Uint8Array([1, 2, 3])]), 4, 5, -2, 3, { imageOrientation: 'flipY', resizeWidth: 8, resizeQuality: 'pixelated' });
  for (let i = 0; i < 5 && !decodes.length; i++) await settle();
  assert.deepEqual(decodes, [{ bytes: [1, 2, 3], shape: { crop: [2, 5, 2, 3], resize: [8, 0], quality: 'pixelated', flipY: true } }]);
  bitmapDone(1, make(8, 12));
  const bitmap = await done(answer);
  assert.deepEqual([bitmap.width, bitmap.height], [8, 12]);
});

test('a decode past the budget rejects QuotaExceededError; data that does not decode, InvalidStateError', async t => {
  natives(t);
  const over = name(createImageBitmap(new Blob([new Uint8Array([1])])));
  const broken = name(createImageBitmap(new Blob([new Uint8Array([2])])));
  await settle(); await settle();
  bitmapDone(1, { error: 'QuotaExceededError', message: 'past the budget' });
  bitmapDone(2, { error: 'InvalidStateError', message: 'the image is empty' });
  assert.equal(await over, 'QuotaExceededError');
  assert.equal(await broken, 'InvalidStateError');
});

test('the standard argument errors: a zero crop side, a zero resize, a bad enum, an unsupported source', async t => {
  natives(t);
  const data = new ImageData(2, 2);
  assert.equal(await name(createImageBitmap(data, 0, 0, 0, 2)), 'RangeError');
  assert.equal(await name(createImageBitmap(data, { resizeWidth: 0 })), 'InvalidStateError');
  assert.equal(await name(createImageBitmap(data, { premultiplyAlpha: 'sometimes' })), 'TypeError');
  assert.equal(await name(createImageBitmap(new OffscreenCanvas(2, 2))), 'TypeError');
  assert.equal(await name(createImageBitmap(data, 0, 0)), 'TypeError');
});

test('ImageData takes sRGB settings only', () => {
  assert.equal(new ImageData(1, 1, { colorSpace: 'srgb' }).colorSpace, 'srgb');
  assert.equal(thrown(() => new ImageData(1, 1, { colorSpace: 'display-p3' })), 'NotSupportedError');
  assert.equal(thrown(() => new ImageData(new Uint8ClampedArray(4), 1, 1, { colorSpace: 'rec2020' })), 'TypeError');
});

async function device(t) {
  const flushed = [];
  Object.assign(globalThis, {
    __lingxiaGpuAdapter: () => JSON.stringify({ features: ['core-features-and-limits'], limits: {}, info: {} }),
    __lingxiaGpuRequestDevice: request => JSON.stringify({ device: 1, features: JSON.parse(request).features, limits: {}, info: {} }),
    __lingxiaGpuDestroy: () => true,
    __lingxiaGpuTakeLost: () => '',
    __lingxiaGpuFlush: (id, words, byteLength, arena, arenaLength) => {
      flushed.push(...decode(new Uint32Array(words.buffer, 0, byteLength / 4), arena.subarray(0, arenaLength)));
      return 0;
    },
    __lingxiaGpuTake: () => JSON.stringify({ done: [], errors: [] }),
    __lingxiaGpuPoll: () => 0,
  });
  t.after(() => { resetGpuDevices(); for (const key of Object.keys(globalThis)) if (key.startsWith('__lingxiaGpu')) delete globalThis[key]; });
  const adapter = await done(gpu.requestAdapter());
  const d = await done(adapter.requestDevice());
  const texture = d.createTexture({ size: [4, 4], format: 'rgba8unorm', usage: 0x14 });
  return { d, texture, flushed };
}

test('copyExternalImageToTexture crosses at the call with the bitmap, origin and flip', async t => {
  const { made } = natives(t);
  const { d, texture, flushed } = await device(t);
  const bitmap = await done(createImageBitmap(new ImageData(4, 4)));
  flushed.length = 0;
  d.queue.copyExternalImageToTexture({ source: bitmap, origin: [1, 2], flipY: true }, { texture, premultipliedAlpha: true }, [3, 2]);
  // Crossed before the task ended: closing right after is safe.
  const copy = flushed.find(command => command.op === 'copyExternalImageToTexture');
  assert.equal(copy.bitmap, made[0]);
  assert.deepEqual([copy.sourceX, copy.sourceY, copy.flipY], [1, 2, true]);
  assert.equal(copy.destination.premultipliedAlpha, true);
  assert.deepEqual(copy.size, { width: 3, height: 2, depthOrArrayLayers: 1 });
});

test('an ImageData copies through a native bitmap made and closed around the copy', async t => {
  const { closed, made } = natives(t);
  const { d, texture, flushed } = await device(t);
  d.queue.copyExternalImageToTexture({ source: new ImageData(2, 2) }, { texture }, { width: 2, height: 2 });
  assert.equal(made.length, 1);
  assert.equal(flushed.find(command => command.op === 'copyExternalImageToTexture').bitmap, made[0]);
  assert.deepEqual(closed, made);
});

test("the copy's errors in the standard's order, and canvas sources", async t => {
  natives(t);
  const { d, texture, flushed } = await device(t);
  const bitmap = await done(createImageBitmap(new ImageData(2, 2)));
  const copy = (source, size) => thrown(() => d.queue.copyExternalImageToTexture({ source }, { texture }, size));
  assert.equal(copy(bitmap, [3, 1]), 'OperationError');
  assert.equal(copy(bitmap, [1, 1, 2]), 'OperationError');
  assert.equal(copy(bitmap, [1, 2, 3, 4]), 'TypeError');
  bitmap.close();
  // A closed bitmap reads 0 × 0, so a nonzero copy is out of range first.
  assert.equal(copy(bitmap, [1, 1]), 'OperationError');
  assert.equal(copy(bitmap, [0, 0]), 'InvalidStateError');
  assert.equal(copy({}, [1, 1]), 'TypeError');
  assert.equal(copy(new OffscreenCanvas(0, 0), [0, 0]), 'InvalidStateError');
  // A canvas with no context is the standard's transparent black: bitmap 0.
  flushed.length = 0;
  assert.equal(copy(new OffscreenCanvas(2, 2), [2, 2]), 'ok');
  assert.equal(flushed.find(command => command.op === 'copyExternalImageToTexture').bitmap, 0);
  const drawn = new OffscreenCanvas(2, 2);
  drawn.getContext('webgpu');
  assert.equal(copy(drawn, [2, 2]), 'NotSupportedError');
});
