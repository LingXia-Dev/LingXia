import type { Inline, JinshuBlock, JinshuDocument } from '../schema/types';

interface DocIdIndex {
  /** Maps every block, list item, table row, column, and inline atom id to its owning top-level block id. */
  readonly topById: ReadonlyMap<string, string>;
  /** Maps every addressable id to the nearest element id rendered in the DOM (inline atoms map to their host block/item/row). */
  readonly revealById: ReadonlyMap<string, string>;
}

const indexCache = new WeakMap<JinshuDocument, DocIdIndex>();

function buildDocIdIndex(doc: JinshuDocument): DocIdIndex {
  const cached = indexCache.get(doc);
  if (cached) return cached;

  const topById = new Map<string, string>();
  const revealById = new Map<string, string>();

  const markInlines = (inlines: readonly Inline[] | undefined, topId: string, revealOwner: string) => {
    if (!inlines) return;
    for (const item of inlines) {
      const atom = item as { inline?: unknown; id?: unknown };
      if (typeof atom.inline === 'string' && typeof atom.id === 'string') {
        topById.set(atom.id, topId);
        revealById.set(atom.id, revealOwner);
      }
    }
  };

  const visit = (blk: JinshuBlock, topId: string) => {
    topById.set(blk.id, topId);
    revealById.set(blk.id, blk.id);
    if ('runs' in blk && Array.isArray(blk.runs)) markInlines(blk.runs, topId, blk.id);

    if (blk.type === 'callout') {
      markInlines(blk.title, topId, blk.id);
      for (const child of blk.blocks) visit(child, topId);
    } else if (blk.type === 'quote') {
      for (const child of blk.blocks) visit(child, topId);
    } else if (blk.type === 'details') {
      markInlines(blk.summary, topId, blk.id);
      for (const child of blk.blocks) visit(child, topId);
    } else if (blk.type === 'list') {
      for (const item of blk.items) {
        topById.set(item.id, topId);
        revealById.set(item.id, item.id);
        markInlines(item.runs, topId, item.id);
        for (const child of item.blocks ?? []) visit(child, topId);
      }
    } else if (blk.type === 'table') {
      for (const row of blk.rows) {
        topById.set(row.id, topId);
        revealById.set(row.id, row.id);
        for (const cell of row.cells) markInlines(cell.runs, topId, row.id);
      }
    } else if (blk.type === 'columns') {
      for (const col of blk.columns) {
        topById.set(col.id, topId);
        revealById.set(col.id, col.id);
        for (const child of col.blocks) visit(child, topId);
      }
    } else if (blk.type === 'image' || blk.type === 'video') {
      markInlines(blk.caption, topId, blk.id);
    } else if (blk.type === 'audio') {
      for (const child of blk.transcript ?? []) visit(child, topId);
    } else if ('blocks' in blk && Array.isArray(blk.blocks)) {
      for (const child of blk.blocks as readonly JinshuBlock[]) visit(child, topId);
    } else if (blk.type.startsWith('x-')) {
      // Extension blocks may nest arbitrary non-attribute sub-records with ids; index them once here.
      const scanExt = (node: unknown, owner: string) => {
        if (Array.isArray(node)) {
          for (const entry of node) scanExt(entry, owner);
          return;
        }
        if (!node || typeof node !== 'object') return;
        const rec = node as Record<string, unknown>;
        const isAtom = typeof rec.inline === 'string';
        const id = typeof rec.id === 'string' ? rec.id : undefined;
        if (id && !topById.has(id)) {
          topById.set(id, topId);
          revealById.set(id, isAtom ? owner : id);
        }
        const nextOwner = !isAtom && id ? id : owner;
        for (const key in rec) {
          if (key === 'attributes') continue;
          const val = rec[key];
          if (val && typeof val === 'object') scanExt(val, nextOwner);
        }
      };
      scanExt(blk, blk.id);
    }
  };

  for (const top of doc.blocks) visit(top, top.id);
  const built: DocIdIndex = { topById, revealById };
  indexCache.set(doc, built);
  return built;
}

/** O(1) WeakMap-indexed lookup of the top-level block holding `id` (or `null` when absent). */
export function topLevelBlockId(doc: JinshuDocument, id: string): string | null {
  return buildDocIdIndex(doc).topById.get(id) ?? null;
}

/** O(1) WeakMap-indexed lookup of the nearest DOM element id carrying `id` (or `undefined` when absent). */
export function revealOwnerId(doc: JinshuDocument, id: string): string | undefined {
  return buildDocIdIndex(doc).revealById.get(id);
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
