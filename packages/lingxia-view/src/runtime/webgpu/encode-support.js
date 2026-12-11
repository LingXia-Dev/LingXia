// What the generated encoders convert with.
export { u32, i32, u64, float, double, string } from './idl.js';
import { string, typeError } from './idl.js';

/** Scratch for writing an f64 as two words. */
export const F64 = new Float64Array(1);
export const F64W = new Uint32Array(F64.buffer);

/** An enum value's index: the fast path is one Map lookup. */
export function enumIndex(table, value, what) {
  const index = table.get(value);
  if (index !== undefined) return index;
  const converted = string(value, what);
  const again = table.get(converted);
  if (again === undefined) throw typeError(`${what}: '${converted}' is not a valid value`);
  return again;
}

/** `[Clamp] unsigned short`. */
export function clampU16(value) {
  const x = Number(value);
  if (Number.isNaN(x)) return 0;
  // Round half to even, as WebIDL [Clamp] does.
  const clamped = Math.min(Math.max(x, 0), 65535);
  const floor = Math.floor(clamped), frac = clamped - floor;
  return frac > 0.5 || (frac === 0.5 && floor % 2 === 1) ? floor + 1 : floor;
}
