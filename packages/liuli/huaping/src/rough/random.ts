// MIT License, Copyright (c) 2019 Preet Shihn; the notice is in NOTICE.md.

/**
 * A repeatable stream of numbers in 0..1. The recurrence is the one other tools drawing this format
 * use, so the same `seed` gives the same picture there.
 */
export function randomStream(seed: number): () => number {
  // A zero seed would only ever give zero.
  let state = seed || 1;
  return () => ((2 ** 31 - 1) & (state = Math.imul(48271, state))) / 2 ** 31;
}
