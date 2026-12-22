// Object ids of one device. `destroy()` keeps an id: a destroyed buffer or texture is still a
// valid handle whose errors surface natively. An id is freed only when its wrapper is collected,
// and that free travels in the device's stream, after every command that could still name it.

/** A device's id allocator: u32, 0 is none, freed ids are reused. */
export class Ids {
  #free = [];
  #pending = [];
  #next = 1;
  /** Allocates an id for an in-stream command (may reuse ids released earlier in the same stream). */
  alloc() {
    if (this.#pending.length) return this.#pending.pop();
    return this.#free.length ? this.#free.pop() : this.#next++;
  }
  /** Allocates an id for an immediate native call that runs ahead of the buffered stream. */
  allocImmediate() { return this.#free.length ? this.#free.pop() : this.#next++; }
  /** Releases an id; in-stream commands may reuse it now, immediate calls wait until flush. */
  release(id) { this.#pending.push(id); }
  /** Moves released ids to `#free` once the stream carrying their drop/consume has flushed. */
  commit() {
    const pending = this.#pending;
    if (!pending.length) return;
    for (let i = 0; i < pending.length; i++) this.#free.push(pending[i]);
    pending.length = 0;
  }
  /** Ids handed out and not released. */
  get live() { return this.#next - 1 - this.#free.length - this.#pending.length; }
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
