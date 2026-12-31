/** Ids in a row that takes one in or out anywhere without counting the rest again. */
export interface Chain {
  /** What is right under an id; null at the bottom. */
  below(id: string): string | null;
  /** What is right over it; null at the top. */
  above(id: string): string | null;
  top(): string | null;
  /** Puts ids over one that is there, or at the bottom for null. */
  put(ids: Iterable<string>, over: string | null): void;
  take(id: string): void;
  /** From the bottom up. */
  ids(): string[];
}

/** The row of these elements, whose places `placeOf` tells: only what is taken out or put in is written down. */
export function chainOver(all: readonly { readonly id: string }[], placeOf: (id: string) => number): Chain {
  // null stands under the first and over the last, so both ends are links like the others.
  const up = new Map<string | null, string | null>();
  const down = new Map<string | null, string | null>();
  const over = (id: string | null) => up.get(id) ?? (up.has(id) ? null : (all[id === null ? 0 : placeOf(id) + 1]?.id ?? null));
  const under = (id: string | null) => down.get(id) ?? (down.has(id) ? null : (all[(id === null ? all.length : placeOf(id)) - 1]?.id ?? null));
  const join = (low: string | null, high: string | null) => {
    up.set(low, high);
    down.set(high, low);
  };
  return {
    below: under,
    above: over,
    top: () => under(null),
    put(ids, at) {
      const next = over(at);
      let last = at;
      for (const id of ids) {
        join(last, id);
        last = id;
      }
      join(last, next);
    },
    take(id) {
      join(under(id), over(id));
      up.set(id, null);
      down.set(id, null);
    },
    ids() {
      const row: string[] = [];
      for (let id = over(null); id !== null; id = over(id)) row.push(id);
      return row;
    },
  };
}
