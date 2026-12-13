// WebIDL conversions the WebGPU binding applies at each call, and the errors it throws. The
// integer and enum fast paths cost one compare; the full conversion runs only when it fails.
import { DOMException } from '../events.js';

export const MAX_SAFE = 2 ** 53 - 1;
// The largest double below 2^64: `[EnforceRange] unsigned long long` takes every finite one.
const MAX_U64 = 2 ** 64 - 2 ** 11;
const FLT_MAX = 3.4028234663852886e38;

export const typeError = message => TypeError(message);
export const rangeError = message => RangeError(message);
export const operationError = message => new DOMException(message, 'OperationError');
export const invalidState = message => new DOMException(message, 'InvalidStateError');
export const abortError = message => new DOMException(message, 'AbortError');

// WebIDL ToNumber: a BigInt or a Symbol throws, everything else coerces.
function number(value, what) {
  if (typeof value === 'bigint' || typeof value === 'symbol') throw typeError(`${what}: ${typeof value} is not a number`);
  return Number(value);
}

/** `[EnforceRange]` integer conversion into `min`…`max`. */
export function enforceRange(value, min, max, what) {
  let x = number(value, what);
  if (!Number.isFinite(x)) throw typeError(`${what}: ${x} is not a finite number`);
  x = Math.trunc(x);
  if (x < min || x > max) throw typeError(`${what}: ${x} is outside ${min}…${max}`);
  return x === 0 ? 0 : x;
}

/** `[EnforceRange] unsigned long`. */
export const u32 = (value, what) => typeof value === 'number' && (value >>> 0) === value ? value : enforceRange(value, 0, 0xffffffff, what);
/** `[EnforceRange] long`. */
export const i32 = (value, what) => typeof value === 'number' && (value | 0) === value ? value : enforceRange(value, -0x80000000, 0x7fffffff, what);
/** `[EnforceRange] unsigned long long`: past 2^53 a number crosses as its nearest double. */
export const u64 = (value, what) => typeof value === 'number' && (value >>> 0) === value ? value : enforceRange(value, 0, MAX_U64, what);

/** A restricted `double`: NaN and ±Infinity throw. */
export function double(value, what) {
  const x = typeof value === 'number' ? value : number(value, what);
  if (!Number.isFinite(x)) throw typeError(`${what}: ${x} is not a finite number`);
  return x;
}

/** A restricted `float`: also throws when it rounds past the float range. */
export function float(value, what) {
  const x = double(value, what);
  if (Math.abs(x) > FLT_MAX && !Number.isFinite(Math.fround(x))) throw typeError(`${what}: ${x} is outside the float range`);
  return x;
}

export const bool = value => !!value;

/** `DOMString`/`USVString`. */
export function string(value, what) {
  if (typeof value === 'string') return value;
  if (typeof value === 'symbol') throw typeError(`${what}: a Symbol is not a string`);
  return String(value);
}

/** `USVString`: a lone surrogate becomes U+FFFD. */
export function usv(value, what) {
  const s = string(value, what);
  if (typeof s.toWellFormed === 'function') return s.toWellFormed();
  return /[\ud800-\udfff]/.test(s) ? s.replace(/[\ud800-\udbff](?![\udc00-\udfff])|(?<![\ud800-\udbff])[\udc00-\udfff]/g, '\ufffd') : s;
}

/** An enum value: anything else is a TypeError (spec L1522). */
export function enumValue(value, values, what) {
  const s = typeof value === 'string' ? value : string(value, what);
  if (!values.has(s)) throw typeError(`${what}: '${s}' is not a valid value`);
  return s;
}

/** A dictionary argument: undefined and null are the empty dictionary. */
export function dictionary(value, what) {
  if (value === undefined || value === null) return EMPTY;
  if (typeof value !== 'object' && typeof value !== 'function') throw typeError(`${what}: a dictionary must be an object`);
  return value;
}
const EMPTY = Object.freeze({});

/** A `required` member: absent (or undefined) is a TypeError. */
export function required(dict, key, what) {
  const value = dict[key];
  if (value === undefined) throw typeError(`${what}: '${key}' is required`);
  return value;
}

/** A `sequence<T>`: any iterable, converted element by element. */
export function sequence(value, convert, what) {
  if (value === null || (typeof value !== 'object' && typeof value !== 'function') || typeof value[Symbol.iterator] !== 'function')
    throw typeError(`${what}: a sequence must be iterable`);
  const out = [];
  let i = 0;
  for (const item of value) out.push(convert(item, `${what}[${i++}]`));
  return out;
}

/** A `record<DOMString, T>`: own enumerable string keys. */
export function record(value, convert, what) {
  const dict = dictionary(value, what);
  const out = [];
  for (const key of Object.keys(dict)) out.push([key, convert(dict[key], `${what}.${key}`)]);
  return out;
}

/** A promise-returning operation: an exception thrown while converting becomes its rejection. */
export function promising(run) {
  try { return Promise.resolve(run()); } catch (error) { return Promise.reject(error); }
}

export const GPU_FEATURE_NAMES = new Set([
  'core-features-and-limits', 'depth-clip-control', 'depth32float-stencil8', 'texture-compression-bc',
  'texture-compression-bc-sliced-3d', 'texture-compression-etc2', 'texture-compression-astc',
  'texture-compression-astc-sliced-3d', 'timestamp-query', 'indirect-first-instance', 'shader-f16',
  'rg11b10ufloat-renderable', 'bgra8unorm-storage', 'float32-filterable', 'float32-blendable', 'clip-distances',
  'dual-source-blending', 'subgroups', 'texture-formats-tier1', 'texture-formats-tier2', 'primitive-index',
  'texture-component-swizzle', 'subgroup-size-control', 'texture-compression-unaligned', 'atomic-vec2u-min-max',
]);
export const POWER_PREFERENCES = new Set(['low-power', 'high-performance']);
