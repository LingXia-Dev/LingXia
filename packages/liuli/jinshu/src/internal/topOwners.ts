import { inlineKind } from '../schema/helpers';
import { indexOf } from '../schema/holdings';
import type { JinshuDocument } from '../schema/types';

/** The top-level block that is or holds `id`: a block, list item, column, table row or inline atom. */
export function topLevelBlockId(doc: JinshuDocument, id: string): string | null {
  return indexOf(doc).blockOf(id)?.id ?? null;
}

/** The element that shows `id`; for an inline atom the block, item or row its text is in. */
export function revealOwnerId(doc: JinshuDocument, id: string): string | undefined {
  const index = indexOf(doc);
  const top = index.blockOf(id);
  if (!top || !index.atomOf(id)) return top && id;
  const hostOf = (value: unknown, host: string): string | undefined => {
    if (value === null || typeof value !== 'object') return undefined;
    const own = Array.isArray(value) ? undefined : (value as { readonly id?: unknown }).id;
    if (inlineKind(value) === 'atom') return own === id ? host : undefined;
    for (const inner of Object.values(value)) {
      const found = hostOf(inner, typeof own === 'string' ? own : host);
      if (found !== undefined) return found;
    }
    return undefined;
  };
  return hostOf(top, top.id);
}

/**
 * Returns `slot.current` when every own property of `next` is `Object.is`-equal to `slot.current`;
 * otherwise stores and returns `next`. Keeps `BlockRenderContext` referentially stable across re-renders
 * so `<BlockBody>` hits `Object.is(props.ctx, prev.ctx)` in one pointer check.
 */
export function shallowMemoObject<T extends object>(slot: { current: T | null }, next: T): T {
  const prev = slot.current;
  if (prev !== null) {
    const prevRec = prev as Record<string, unknown>;
    const nextRec = next as Record<string, unknown>;
    const nextKeys = Object.keys(nextRec);
    if (nextKeys.length === Object.keys(prevRec).length) {
      let same = true;
      for (let i = 0; i < nextKeys.length; i++) {
        const k = nextKeys[i];
        if (!Object.prototype.hasOwnProperty.call(prevRec, k) || !Object.is(prevRec[k], nextRec[k])) {
          same = false;
          break;
        }
      }
      if (same) return prev;
    }
  }
  slot.current = next;
  return next;
}
