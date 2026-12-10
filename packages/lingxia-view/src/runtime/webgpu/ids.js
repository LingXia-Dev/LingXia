// Object ids of one device. `destroy()` keeps an id: a destroyed buffer or texture is still a
// valid handle whose errors surface natively. An id is freed only when its wrapper is collected,
// and that free travels in the device's stream, after every command that could still name it.

/** A device's id allocator: u32, 0 is none, freed ids are reused. */
export class Ids {
  #free = [];
  #next = 1;
  alloc() { return this.#free.length ? this.#free.pop() : this.#next++; }
  release(id) { this.#free.push(id); }
  /** Ids handed out and not released. */
  get live() { return this.#next - 1 - this.#free.length; }
}

// Held per wrapper: its device's state and its id, never the wrapper itself.
const registry = typeof FinalizationRegistry === 'function'
  ? new FinalizationRegistry(held => held.owner.collected(held.id))
  : null;

/**
 * Tracks `wrapper` so its id leaves through `owner.collected(id)` once it is collected. The
 * owner ignores ids of a device that has ended: its whole table went with it.
 */
export function track(wrapper, owner, id) {
  registry?.register(wrapper, { owner, id });
}
