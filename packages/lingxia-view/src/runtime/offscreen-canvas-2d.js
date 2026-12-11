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

const dirty = new Set();
const collected = typeof FinalizationRegistry === 'function'
  ? new FinalizationRegistry(id => globalThis.__lingxiaOffscreen2dClose?.(id)) : null;

const named = (name, message) => new DOMException(message, name);

function checkLimits(width, height, what) {
  if (width === 0 || height === 0) return;
  if (width > MAX_SIDE || height > MAX_SIDE || width * height > MAX_PIXELS) {
    throw named('InvalidStateError', `${what}: ${width}×${height} is past the limit of ${MAX_SIDE} px a side and ${MAX_PIXELS} pixels`);
  }
}

function checkNative(raw, what) {
  if (typeof raw !== 'string') return {};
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
    state.recorder = createRecorder({ defaultPaint: '#000000', target: this, onCommand });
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
          const raw = globalThis.__lingxiaOffscreen2dGetImageData?.(state.id, x, y, w, h);
          const pixels = raw instanceof ArrayBuffer ? new Uint8ClampedArray(raw)
            : raw instanceof Uint8Array ? new Uint8ClampedArray(raw.buffer, raw.byteOffset, raw.byteLength)
            : new Uint8ClampedArray(w * h * 4);
          return new ImageData(pixels, w, h);
        },
      },
    });
    if (id) collected?.register(this, id, this);
  }
}

/** Creates the 2D context and its native backing store (within the page bitmap budget). */
export function create2DContext(canvas, options) {
  if (options !== undefined && options !== null && typeof options !== 'object') {
    throw TypeError("getContext('2d'): options must be an object");
  }
  const alpha = options?.alpha !== undefined ? Boolean(options.alpha) : true;
  checkLimits(canvas.width, canvas.height, "OffscreenCanvas.getContext('2d')");
  let id = 0;
  if (typeof globalThis.__lingxiaOffscreen2dCreate === 'function') {
    const made = checkNative(globalThis.__lingxiaOffscreen2dCreate(canvas.width, canvas.height, alpha), "OffscreenCanvas.getContext('2d')");
    id = made.id;
  }
  return new OffscreenCanvasRenderingContext2D(INTERNAL, canvas, id);
}

/** Resets the 2D context state and resizes its native backing store when width or height changes. */
export function resize2DContext(ctx, width, height) {
  const state = ctx[STATE];
  dirty.delete(ctx);
  state.recorder.resetAll();
  checkLimits(width, height, 'OffscreenCanvas');
  if (typeof globalThis.__lingxiaOffscreen2dResize === 'function') {
    checkNative(globalThis.__lingxiaOffscreen2dResize(state.id, width, height), 'OffscreenCanvas');
  }
}

/** Flushes any recorded draw ops for `ctx` to native now. */
export function flush2DContext(ctx) {
  dirty.delete(ctx);
  const state = ctx[STATE];
  const drawing = state.recorder.take();
  if (!drawing) return;
  if (typeof globalThis.__lingxiaOffscreen2dFlush === 'function') {
    checkNative(
      globalThis.__lingxiaOffscreen2dFlush(state.id, drawing.ops, drawing.styles, drawing.texts, drawing.pixels),
      'OffscreenCanvasRenderingContext2D',
    );
  }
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
  return globalThis.__lingxiaOffscreen2dBitmap?.(state.id) ?? 0;
}

/** Flushes `ctx`, moves its pixels to a new `ImageBitmap`, and clears the canvas. */
export function transfer2DToImageBitmap(canvas, ctx) {
  if (!canvas.width || !canvas.height) {
    throw named('InvalidStateError', 'transferToImageBitmap: the OffscreenCanvas has no pixels');
  }
  flush2DContext(ctx);
  const state = ctx[STATE];
  if (typeof globalThis.__lingxiaOffscreen2dTransfer !== 'function') {
    return wrapBitmap(0, canvas.width, canvas.height);
  }
  const made = checkNative(globalThis.__lingxiaOffscreen2dTransfer(state.id), 'transferToImageBitmap');
  return wrapBitmap(made.id, made.width, made.height);
}

/** Flushes `ctx` (if any) and encodes the canvas as a PNG or JPEG `Blob`. */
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
    const encoded = globalThis.__lingxiaOffscreen2dEncode?.(id, canvas.width, canvas.height, type, quality);
    if (typeof encoded === 'string') throw named('InvalidStateError', `convertToBlob: ${encoded}`);
    const bytes = encoded instanceof ArrayBuffer ? new Uint8Array(encoded)
      : encoded instanceof Uint8Array ? encoded : new Uint8Array(0);
    return Promise.resolve(new Blob([bytes], { type }));
  } catch (error) {
    return Promise.reject(error);
  }
}

export function resetOffscreen2d() {
  dirty.clear();
  unmark(OFFSCREEN_2D);
}
