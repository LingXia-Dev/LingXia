import type { JinshuBlock, JinshuDocument } from '../schema/types.ts';
import { normalizeDocument } from '../schema/validate.ts';

/** What changed between two documents, to patch the older into the newer by block id. */
export interface DocDelta {
  /** Top-level blocks that are new or changed, whole. */
  readonly blocks: readonly JinshuBlock[];
  /** Every top-level id in order; only when a block came, went or moved. */
  readonly order?: readonly string[];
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
  const before = new Map<string, JinshuBlock>();
  for (const b of prev.blocks) before.set(b.id, b);
  if (before.size !== prev.blocks.length) return null;
  const blocks: JinshuBlock[] = [];
  const seen = new Set<string>();
  let reordered = prev.blocks.length !== next.blocks.length;
  next.blocks.forEach((b, i) => {
    seen.add(b.id);
    if (before.get(b.id) !== b) blocks.push(b);
    if (!reordered && prev.blocks[i].id !== b.id) reordered = true;
  });
  if (seen.size !== next.blocks.length || (blocks.length > 0 && blocks.length >= next.blocks.length)) return null;
  const a = headOf(prev) as Record<string, unknown>;
  const b = headOf(next) as Record<string, unknown>;
  const keys = new Set([...Object.keys(a), ...Object.keys(b)]);
  const headChanged = [...keys].some(k => a[k] !== b[k] && JSON.stringify(a[k]) !== JSON.stringify(b[k]));
  return {
    blocks,
    ...(reordered ? { order: next.blocks.map(x => x.id) } : {}),
    ...(headChanged ? { head: b as Omit<JinshuDocument, 'blocks'> } : {}),
  };
}

/** `prev` patched by `delta`; every block the delta does not carry stays the same object. Throws when they do not fit. */
export function applyDocDelta(prev: JinshuDocument, delta: DocDelta): JinshuDocument {
  const byId = new Map<string, JinshuBlock>();
  for (const b of prev.blocks) byId.set(b.id, b);
  if (!delta.order && delta.blocks.some(b => !byId.has(b.id))) throw new Error('delta adds a block without an order');
  for (const b of delta.blocks) byId.set(b.id, b);
  const ids = delta.order ?? prev.blocks.map(b => b.id);
  const blocks = ids.map(id => {
    const block = byId.get(id);
    if (!block) throw new Error(`delta names block "${id}" the page does not have`);
    return block;
  });
  return { ...(delta.head ?? headOf(prev)), blocks } as JinshuDocument;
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
  return normalizeDocument(applyDocDelta(prev, msg));
}
