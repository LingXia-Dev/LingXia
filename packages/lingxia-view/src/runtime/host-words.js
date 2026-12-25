// Words the host reads without calling into the isolate: word 0 marks what waits for a take,
// word 1 holds the last render's environment reads. A mark may stay after its queue empties
// (the take then finds nothing), but every queueing sets it: the host skips a take whose bit is clear.
const words = globalThis.__lingxiaHostWords instanceof Uint32Array ? globalThis.__lingxiaHostWords : new Uint32Array(2);

/** Bits of word 0; the host's `engine::words` names the same ones. LOCAL stays exact: it is set
 * exactly while a local update or an invalidation waits. */
export const FAILURE = 2, PICKER = 4, HAPTIC = 8, REVEALS = 16, MEASURES = 32, KEYS = 64,
  REQUESTS = 128, ERRORS = 256, AUTOMATION = 512, TIMERS = 1024, LOCAL = 2048,
  // Set exactly while requestAnimationFrame callbacks wait for a frame.
  FRAME = 4096,
  // Set when any 2D OffscreenCanvas has draw ops waiting to flush at task end.
  OFFSCREEN_2D = 8192,
  // What a handler leaves for a render to show, or for the host to take with a rendered frame.
  DRAWS = LOCAL | REVEALS | MEASURES;

export function mark(bits) { words[0] |= bits; }
export function unmark(bits) { words[0] &= ~bits; }
export function setEnvReads(reads) { words[1] = reads; }
