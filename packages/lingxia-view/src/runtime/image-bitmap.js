// `createImageBitmap` and `ImageBitmap`: the pixels live natively and the page holds an id. A
// Blob decodes off the page's thread and resolves as a task of the page; an `ImageData` or a
// bitmap copies at the call. `close()` frees at once; the page's teardown frees the rest.
import { DOMException } from './events.js';
import { ImageData } from './canvas.js';

const ID = Symbol('bitmap'), WIDTH = Symbol('width'), HEIGHT = Symbol('height');
const INTERNAL = Symbol('internal');
// Decodes the page waits for, by job.
const waiting = new Map();
const collected = typeof FinalizationRegistry === 'function'
  ? new FinalizationRegistry(id => globalThis.__lingxiaBitmapClose?.(id)) : null;

const named = (name, message) => new DOMException(message, name);
const ORIENTATIONS = ['from-image', 'flipY', 'none'];
const PREMULTIPLY = ['default', 'premultiply', 'none'];
const CONVERSIONS = ['default', 'none'];
const QUALITIES = ['pixelated', 'low', 'medium', 'high'];

/** The standard `ImageBitmap`: decoded pixels held natively, never in JS. */
export class ImageBitmap {
  constructor(token, id, width, height) {
    if (token !== INTERNAL) throw TypeError('Illegal constructor');
    this[ID] = id; this[WIDTH] = width; this[HEIGHT] = height;
    collected?.register(this, id, this);
  }
  /** 0 once closed, as the standard's detached bitmap. */
  get width() { return this[ID] ? this[WIDTH] : 0; }
  get height() { return this[ID] ? this[HEIGHT] : 0; }
  close() {
    const id = this[ID];
    if (!id) return;
    this[ID] = 0;
    collected?.unregister(this);
    globalThis.__lingxiaBitmapClose?.(id);
  }
}

/** The native id of `bitmap`, 0 once closed. */
export const bitmapId = bitmap => bitmap[ID];

/** Wraps an existing native bitmap id as an `ImageBitmap` (e.g. from `transferToImageBitmap`). */
export const wrapBitmap = (id, width, height) => new ImageBitmap(INTERNAL, id, width, height);

/** Native: one `ImageData`'s pixels as a native bitmap for one copy; its id, which the caller closes. */
export function pixelsBitmap(image) {
  const made = JSON.parse(globalThis.__lingxiaBitmapMake(0, bytesOf(image), image.width, image.height, '{}'));
  if (made.error) throw named(made.error, `copyExternalImageToTexture: ${made.message}`);
  return made.id;
}

const bytesOf = image => new Uint8Array(image.data.buffer, image.data.byteOffset, image.data.byteLength);

function enumOption(value, values, what) {
  if (value === undefined) return values[0];
  const text = String(value);
  if (!values.includes(text)) throw TypeError(`createImageBitmap: '${text}' is not a valid ${what}`);
  return text;
}

function dimension(value, what) {
  if (value === undefined) return undefined;
  const n = Number(value);
  if (!Number.isFinite(n) || Math.trunc(n) < 0 || Math.trunc(n) > 0xffffffff) throw TypeError(`createImageBitmap: ${what} ${value} is outside 0…4294967295`);
  if (Math.trunc(n) === 0) throw named('InvalidStateError', `createImageBitmap: ${what} must be positive`);
  return Math.trunc(n);
}

const long = value => {
  const n = Number(value);
  if (!Number.isFinite(n)) throw TypeError(`createImageBitmap: ${value} is not a finite number`);
  return Math.trunc(n);
};

/** What native shapes the source with: the crop, the size and the flip, from the standard's arguments. */
function shapeOf(rect, options) {
  let crop;
  if (rect) {
    let [sx, sy, sw, sh] = rect.map(long);
    if (sw === 0 || sh === 0) throw RangeError(`createImageBitmap: the crop's ${sw === 0 ? 'width' : 'height'} is 0`);
    if (sw < 0) { sx += sw; sw = -sw; }
    if (sh < 0) { sy += sh; sh = -sh; }
    crop = [sx, sy, sw, sh];
  }
  const o = options ?? {};
  if (typeof o !== 'object') throw TypeError('createImageBitmap: options must be an object');
  const orientation = enumOption(o.imageOrientation, ORIENTATIONS, 'imageOrientation');
  enumOption(o.premultiplyAlpha, PREMULTIPLY, 'premultiplyAlpha');
  enumOption(o.colorSpaceConversion, CONVERSIONS, 'colorSpaceConversion');
  const quality = enumOption(o.resizeQuality, ['low', ...QUALITIES.filter(q => q !== 'low')], 'resizeQuality');
  const rw = dimension(o.resizeWidth, 'resizeWidth'), rh = dimension(o.resizeHeight, 'resizeHeight');
  const shape = {};
  // A side left out (0) follows the other's aspect, natively, once the size is known.
  const resize = rw !== undefined || rh !== undefined ? [rw ?? 0, rh ?? 0] : undefined;
  if (crop) shape.crop = crop;
  if (resize) { shape.resize = resize; shape.quality = quality; }
  if (orientation === 'flipY') shape.flipY = true;
  return shape;
}

function made(answer) {
  const result = JSON.parse(answer);
  if (result.error) throw named(result.error, `createImageBitmap: ${result.message}`);
  return new ImageBitmap(INTERNAL, result.id, result.width, result.height);
}

/** The standard `createImageBitmap`: a `Blob`, an `ImageData` or an `ImageBitmap`, with an optional crop. */
export function createImageBitmap(image, ...rest) {
  try {
    const rect = rest.length >= 4 ? rest.slice(0, 4) : null;
    if (rest.length > 1 && rest.length < 4) throw TypeError('createImageBitmap takes the crop as sx, sy, sw and sh');
    const options = rect ? rest[4] : rest[0];
    if (image instanceof ImageBitmap) {
      if (!image[ID]) throw named('InvalidStateError', 'createImageBitmap: the ImageBitmap is closed');
      const shape = shapeOf(rect, options);
      return Promise.resolve(made(globalThis.__lingxiaBitmapMake(image[ID], undefined, 0, 0, JSON.stringify(shape))));
    }
    if (image instanceof ImageData) {
      const shape = shapeOf(rect, options);
      return Promise.resolve(made(globalThis.__lingxiaBitmapMake(0, bytesOf(image), image.width, image.height, JSON.stringify(shape))));
    }
    if (typeof Blob === 'function' && image instanceof Blob) {
      const shape = shapeOf(rect, options);
      return image.arrayBuffer().then(buffer => new Promise((resolve, reject) => {
        const job = globalThis.__lingxiaBitmapDecode?.(new Uint8Array(buffer), JSON.stringify(shape));
        if (!job) { reject(named('InvalidStateError', 'createImageBitmap: the Blob could not be read')); return; }
        waiting.set(job, { resolve, reject });
      }));
    }
    throw TypeError('createImageBitmap takes a Blob, an ImageData or an ImageBitmap in a View');
  } catch (error) {
    return Promise.reject(error);
  }
}

/** Native: a decode finished, `{ id, width, height }` or `{ error, message }`. */
export function bitmapDone(job, result) {
  const entry = waiting.get(job);
  if (!entry) { if (result?.id) globalThis.__lingxiaBitmapClose?.(result.id); return; }
  waiting.delete(job);
  if (result.error) entry.reject(named(result.error, `createImageBitmap: ${result.message}`));
  else entry.resolve(new ImageBitmap(INTERNAL, result.id, result.width, result.height));
}

export function resetImageBitmaps() { waiting.clear(); }
