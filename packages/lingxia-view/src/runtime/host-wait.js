// The runtime's own waits (a WebGPU request, an adapter still opening, audio resuming): timers
// on the page's queue that are never clamped or throttled, so they settle hidden too. The native
// is taken off the global object as the runtime starts, so page code cannot reach it.
import { pageTimer } from './timers.js';

const native = globalThis.__lingxiaHostTimer;
delete globalThis.__lingxiaHostTimer;

/** Whether this is a View isolate, whose host drives the standard timers. */
export const hostDriven = typeof native === 'function';

/** Calls `fn` after `ms` as a task of the page; outside a View isolate, on the page's timers. */
export function hostWait(ms, what, fn) {
  if (hostDriven) native(ms, fn);
  else pageTimer(ms, what, fn);
}
