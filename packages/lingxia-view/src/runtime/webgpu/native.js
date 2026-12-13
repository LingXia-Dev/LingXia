// The host functions and shared words the binding crosses with. A function is looked up once and
// held, so a per-frame call costs no global lookup; the words carry what native has to tell
// (a stream to send at the task's end, devices with news) without a call.
const held = new Map();
let shared;

/** The host function `__lingxiaGpu<name>`, held after its first lookup. */
export function native(name) {
  let fn = held.get(name);
  if (fn === undefined) {
    fn = globalThis[`__lingxiaGpu${name}`];
    if (fn !== undefined) held.set(name, fn);
  }
  return fn;
}

/**
 * The words the page shares with native, or null where the engine shares no memory:
 * 0, bit 1: a stream holds commands to send when the task ends (the page sets it);
 * 1: devices with news to take, bit `id % 32` (native sets them, the take clears them);
 * 2: devices with callbacks still to come (native keeps it).
 */
export function words() {
  if (shared === undefined) shared = globalThis.__lingxiaGpuWords instanceof Uint32Array ? globalThis.__lingxiaGpuWords : null;
  return shared;
}

export const PENDING = 1;
export const newsBit = id => 1 << (id & 31);

/** Tests replace the host between cases: forget what was held. */
export function resetNatives() {
  held.clear();
  shared = undefined;
}
