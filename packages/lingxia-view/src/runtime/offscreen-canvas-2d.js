// 2D `OffscreenCanvas`: records through the shared `canvas.js` 2D recorder and flushes to native
// once per page task (and before `getImageData`, `transferToImageBitmap`, `convertToBlob` and
// `copyExternalImageToTexture`). Native rasterizes on the CPU into a backing store counted in the
// page's 256 MiB bitmap budget.
import { createRecorder, ImageData } from './canvas.js';
import { DOMException } from './events.js';
import { wrapBitmap } from './image-bitmap.js';
import { limits } from '../generated/contract.js';
import { mark, unmark, OFFSCREEN_2D } from './host-words.js';

const INTERNAL = Symbol('offscreen2d');
const STATE = Symbol('offscreen2dState');
const MAX_SIDE = 4096, MAX_PIXELS = 12_000_000;
const REQUIRED_NATIVES = ['Create', 'Resize', 'Flush', 'GetImageData', 'Transfer', 'Bitmap', 'Encode', 'Close'];

const held = new Map();
const dirty = new Set();
const waitingEncodes = new Map();
const collected = typeof FinalizationRegistry === 'function'
  ? new FinalizationRegistry(id => native('Close')?.(id)) : null;

const named = (name, message) => new DOMException(message, name);

function native(name) {
  let fn = held.get(name);
  if (fn === undefined) {
    fn = globalThis[`__lingxiaOffscreen2d${name}`];
    if (typeof fn === 'function') held.set(name, fn);
    else fn = undefined;
  }
  return fn;
}

function requireNative(name, what) {
  const fn = native(name);
  if (!fn) throw named('NotSupportedError', `${what}: 2D OffscreenCanvas native binding is not available`);
  return fn;
}

/** Tests replace the fake native host between cases: forget cached lookups. */
export function resetOffscreen2dNatives() {
  held.clear();
}

function checkLimits(width, height, what) {
  if (width === 0 || height === 0) return;
  if (width > MAX_SIDE || height > MAX_SIDE || width * height > MAX_PIXELS) {
    throw named('InvalidStateError', `${what}: ${width}×${height} is past the limit of ${MAX_SIDE} px a side and ${MAX_PIXELS} pixels`);
  }
}

function checkNative(raw, what) {
  const result = JSON.parse(raw);
  if (result.error) throw named(result.error, `${what}: ${result.message}`);
  return result;
}

/** The standard `OffscreenCanvasRenderingContext2D`: the shared View 2D surface plus pixel readback. */
export class OffscreenCanvasRenderingContext2D {
  constructor(token, canvas, id) {
    if (token !== INTERNAL) throw TypeError('Illegal constructor');
    const state = { canvas, id, recorder: null };
    const onCommand = () => {
      if (!dirty.has(this)) {
        dirty.add(this);
        mark(OFFSCREEN_2D);
      }
    };
    state.recorder = createRecorder({ defaultPaint: '#000000', target: this, onCommand, cssOnly: true });
    Object.defineProperties(this, {
      [STATE]: { value: state },
      canvas: { get: () => canvas, enumerable: true },
      commit: { value() {}, enumerable: true },
      getImageData: {
        enumerable: true,
        value(sx, sy, sw, sh, settings) {
          if (arguments.length < 4) throw TypeError('getImageData takes 4 arguments');
          const space = settings?.colorSpace;
          if (space !== undefined && space !== 'srgb') {
            if (space !== 'display-p3') throw TypeError(`getImageData: '${space}' is not a colour space`);
            throw named('NotSupportedError', "getImageData: View's pixels are sRGB; 'display-p3' is not supported");
          }
          let x = Math.trunc(Number(sx)), y = Math.trunc(Number(sy));
          let w = Math.trunc(Number(sw)), h = Math.trunc(Number(sh));
          if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(w) || !Number.isFinite(h)) {
            throw TypeError('getImageData takes finite numbers');
          }
          if (w === 0 || h === 0) throw named('IndexSizeError', 'getImageData takes a nonzero width and height');
          if (w < 0) { x += w; w = -w; }
          if (h < 0) { y += h; h = -h; }
          if (w * h * 4 > limits.canvasPixelBytes) throw RangeError(`getImageData holds at most ${limits.canvasPixelBytes} bytes`);
          flush2DContext(this);
          const raw = requireNative('GetImageData', 'getImageData')(state.id, x, y, w, h);
          const pixels = raw instanceof ArrayBuffer ? new Uint8ClampedArray(raw)
            : new Uint8ClampedArray(raw.buffer, raw.byteOffset, raw.byteLength);
          return new ImageData(pixels, w, h);
        },
      },
    });
    collected?.register(this, id, this);
  }
}

/** Creates the 2D context and its native backing store (within the page bitmap budget). */
export function create2DContext(canvas, options) {
  if (options !== undefined && options !== null && typeof options !== 'object') {
    throw TypeError("getContext('2d'): options must be an object");
  }
  for (const name of REQUIRED_NATIVES) requireNative(name, "OffscreenCanvas.getContext('2d')");
  const alpha = options?.alpha !== undefined ? Boolean(options.alpha) : true;
  checkLimits(canvas.width, canvas.height, "OffscreenCanvas.getContext('2d')");
  const made = checkNative(native('Create')(canvas.width, canvas.height, alpha), "OffscreenCanvas.getContext('2d')");
  return new OffscreenCanvasRenderingContext2D(INTERNAL, canvas, made.id);
}

/** Resets the 2D context state and resizes its native backing store when width or height changes. */
export function resize2DContext(ctx, width, height) {
  const state = ctx[STATE];
  dirty.delete(ctx);
  state.recorder.resetAll();
  checkLimits(width, height, 'OffscreenCanvas');
  checkNative(requireNative('Resize', 'OffscreenCanvas')(state.id, width, height), 'OffscreenCanvas');
}

/** Flushes any recorded draw ops for `ctx` to native now. */
export function flush2DContext(ctx) {
  dirty.delete(ctx);
  const state = ctx[STATE];
  const drawing = state.recorder.take();
  if (!drawing) return;
  checkNative(
    requireNative('Flush', 'OffscreenCanvasRenderingContext2D')(state.id, drawing.ops, drawing.styles, drawing.texts, drawing.pixels, drawing.held),
    'OffscreenCanvasRenderingContext2D',
  );
}

/** Native, at the end of a page task: flushes every 2D OffscreenCanvas that recorded ops. */
export function offscreen2dTaskEnd() {
  unmark(OFFSCREEN_2D);
  if (!dirty.size) return;
  for (const ctx of [...dirty]) flush2DContext(ctx);
}

/** Flushes `ctx` and returns the native bitmap id of its backing store (0 when clear transparent). */
export function bitmapIdOf2D(ctx) {
  flush2DContext(ctx);
  const state = ctx[STATE];
  return requireNative('Bitmap', 'copyExternalImageToTexture')(state.id);
}

/** Flushes `ctx`, moves its pixels to a new `ImageBitmap`, and clears the canvas. */
export function transfer2DToImageBitmap(canvas, ctx) {
  if (!canvas.width || !canvas.height) {
    throw named('InvalidStateError', 'transferToImageBitmap: the OffscreenCanvas has no pixels');
  }
  flush2DContext(ctx);
  const state = ctx[STATE];
  const made = checkNative(requireNative('Transfer', 'transferToImageBitmap')(state.id), 'transferToImageBitmap');
  return wrapBitmap(made.id, made.width, made.height);
}

/** Flushes `ctx` (if any), snapshots pixels synchronously, and encodes off the JS thread. */
export function convertToBlob2D(canvas, ctx, options) {
  try {
    const o = options ?? {};
    if (typeof o !== 'object') throw TypeError('convertToBlob: options must be an object');
    const type = o.type === undefined ? 'image/png' : String(o.type).toLowerCase();
    if (type !== 'image/png' && type !== 'image/jpeg') {
      throw named('NotSupportedError', `convertToBlob: '${type}' is not supported; use 'image/png' or 'image/jpeg'`);
    }
    const quality = typeof o.quality === 'number' && Number.isFinite(o.quality) && o.quality >= 0 && o.quality <= 1 ? o.quality : 0.92;
    if (!canvas.width || !canvas.height) {
      throw named('IndexSizeError', 'convertToBlob: the OffscreenCanvas has no pixels');
    }
    if (ctx) flush2DContext(ctx);
    const id = ctx ? ctx[STATE].id : 0;
    const queued = checkNative(requireNative('Encode', 'convertToBlob')(id, canvas.width, canvas.height, type, quality), 'convertToBlob');
    return new Promise((resolve, reject) => {
      waitingEncodes.set(queued.job, { resolve, reject, type });
    });
  } catch (error) {
    return Promise.reject(error);
  }
}

/** Native: an off-thread `convertToBlob` finished with an `ArrayBuffer`/`Uint8Array` or error string. */
export function offscreen2dEncoded(job, result) {
  const entry = waitingEncodes.get(job);
  if (!entry) return;
  waitingEncodes.delete(job);
  if (typeof result === 'string') {
    entry.reject(named('InvalidStateError', `convertToBlob: ${result}`));
    return;
  }
  const bytes = result instanceof ArrayBuffer ? new Uint8Array(result) : result;
  entry.resolve(new Blob([bytes], { type: entry.type }));
}

export function resetOffscreen2d() {
  dirty.clear();
  waitingEncodes.clear();
  unmark(OFFSCREEN_2D);
}
