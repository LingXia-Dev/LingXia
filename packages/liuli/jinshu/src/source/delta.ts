import { followIndex, spanOf } from '../schema/holdings.ts';
import type { JinshuBlock, JinshuDocument, Suggestion } from '../schema/types.ts';
import { normalizeDocument, normalizeNext } from '../schema/validate.ts';

/** What changed between two documents, to patch the older into the newer. */
export interface DocDelta {
  /** Top-level blocks that are new or changed, whole. */
  readonly blocks: readonly JinshuBlock[];
  /** Where each of `blocks` stands in the newer document. */
  readonly at: readonly number[];
  /** When a block came, went or moved: `count` blocks from `from` on give way to those with `ids`. */
  readonly order?: { readonly from: number; readonly count: number; readonly ids: readonly string[] };
  /** The document without its blocks; only when one of those fields changed. */
  readonly head?: Omit<JinshuDocument, 'blocks'>;
}

const headOf = (doc: JinshuDocument): Omit<JinshuDocument, 'blocks'> => {
  const { blocks: _blocks, ...head } = doc;
  return head;
};

/**
 * The delta from `prev` to `next`, comparing blocks by identity: documents are never changed in place, so a
 * block an edit left alone is the same object. Null when it would carry every block, or ids repeat.
 */
export function documentDelta(prev: JinshuDocument, next: JinshuDocument): DocDelta | null {
  const { from, a: end, b: nextEnd } = spanOf(prev.blocks, next.blocks);
  const was = prev.blocks.slice(from, end);
  const now = next.blocks.slice(from, nextEnd);
  const isOrdered = was.length === now.length && was.every((block, i) => block.id === now[i].id);
  const before = isOrdered ? undefined : new Map(was.map(block => [block.id, block]));
  if (before && (before.size < was.length || new Set(now.map(block => block.id)).size < now.length)) return null;
  const blocks: JinshuBlock[] = [];
  const at: number[] = [];
  now.forEach((block, i) => {
    if ((before ? before.get(block.id) : was[i]) === block) return;
    blocks.push(block);
    at.push(from + i);
  });
  if (blocks.length > 0 && blocks.length >= next.blocks.length) return null;
  const a = headOf(prev) as Record<string, unknown>;
  const b = headOf(next) as Record<string, unknown>;
  const keys = new Set([...Object.keys(a), ...Object.keys(b)]);
  const headChanged = [...keys].some(k => a[k] !== b[k] && JSON.stringify(a[k]) !== JSON.stringify(b[k]));
  return {
    blocks,
    at,
    ...(before ? { order: { from, count: was.length, ids: now.map(block => block.id) } } : {}),
    ...(headChanged ? { head: b as Omit<JinshuDocument, 'blocks'> } : {}),
  };
}

/** `prev` patched by `delta`; every block the delta does not carry stays the same object. Throws when they do not fit. */
export function applyDocDelta(prev: JinshuDocument, delta: DocDelta): JinshuDocument {
  let tops: (JinshuBlock | undefined)[] = [...prev.blocks];
  if (delta.order) {
    const { from, count, ids } = delta.order;
    const was = new Map(prev.blocks.slice(from, from + count).map(block => [block.id, block]));
    tops = [...prev.blocks.slice(0, from), ...ids.map(id => was.get(id)), ...prev.blocks.slice(from + count)];
  }
  const { length } = tops;
  delta.blocks.forEach((block, i) => (tops[delta.at[i]] = block));
  if (tops.length !== length || (delta.order && tops.includes(undefined))) throw new Error('delta names blocks the page does not have');
  const next = { ...(delta.head ?? headOf(prev)), blocks: tops } as JinshuDocument;
  followIndex(prev, next);
  return next;
}

/**
 * An editor's copy after a snapshot or a delta, normalized so `applyOps` knows its blocks: a block from the
 * channel is a new object, and only those are normalized and checked again on the next edit.
 */
export function receivedDocument(
  prev: JinshuDocument | null,
  msg: { readonly t: 'snapshot'; readonly doc: JinshuDocument } | ({ readonly t: 'delta' } & DocDelta),
): JinshuDocument {
  if (msg.t === 'snapshot') return normalizeDocument(msg.doc);
  if (!prev) throw new Error('a delta needs a copy to patch');
  return normalizeNext(applyDocDelta(prev, msg), prev);
}

/** What changed in a list whose entries are replaced, never changed in place. New ones go at its end. */
export interface ListDelta<T> {
  /** New or changed entries, whole. */
  readonly changed: readonly T[];
  /** The keys of those that left. */
  readonly gone?: readonly string[];
  /** `changed` is the whole list. @default false */
  readonly all?: boolean;
}

/** From `prev` to `next`; null when nothing changed. The whole list when it did more than lose, change and gain entries. */
export function listDelta<T>(prev: readonly T[], next: readonly T[], keyOf: (entry: T) => string): ListDelta<T> | null {
  const { from, a, b } = spanOf(prev, next);
  if (from === a && from === b) return null;
  const was = new Map(prev.slice(from, a).map(entry => [keyOf(entry), entry]));
  const now = new Set(next.slice(from, b).map(keyOf));
  const gone = [...was.keys()].filter(key => !now.has(key));
  const delta = { changed: next.slice(from, b).filter(entry => was.get(keyOf(entry)) !== entry), ...(gone.length > 0 ? { gone } : {}) };
  const patched = delta.changed.length < next.length ? patchList(prev, delta, keyOf) : [];
  return patched.length === next.length && patched.every((entry, i) => entry === next[i]) ? delta : { changed: next, all: true };
}

/** `prev` with `delta` applied; every entry it does not carry stays the same object. */
export function patchList<T>(prev: readonly T[], delta: ListDelta<T>, keyOf: (entry: T) => string): readonly T[] {
  if (delta.all) return delta.changed;
  const gone = new Set(delta.gone);
  const changed = new Map(delta.changed.map(entry => [keyOf(entry), entry]));
  const kept = prev.flatMap(entry => {
    const key = keyOf(entry);
    if (gone.has(key)) return [];
    const now = changed.get(key);
    changed.delete(key);
    return [now ?? entry];
  });
  return [...kept, ...changed.values()];
}

const idOf = (suggestion: Suggestion) => suggestion.id;

/** The waiting suggestions after a `suggestions` message. */
export const patchSuggestions = (prev: readonly Suggestion[], delta: ListDelta<Suggestion>): readonly Suggestion[] => patchList(prev, delta, idOf);
export const suggestionsDelta = (prev: readonly Suggestion[], next: readonly Suggestion[]): ListDelta<Suggestion> | null => listDelta(prev, next, idOf);
