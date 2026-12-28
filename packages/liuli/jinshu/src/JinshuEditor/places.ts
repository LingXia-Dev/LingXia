import type { JinshuBlock, JinshuDocument, ListBlock, ListItem } from '../schema/types';
import { plainText } from '../schema/helpers';
import { topLevelBlockId } from '../internal/topOwners';

/** Where a block sits. */
export interface BlockPlace {
  readonly block: JinshuBlock;
  /** The blocks it sits among, itself at `index`. */
  readonly siblings: readonly JinshuBlock[];
  readonly index: number;
  /** The block around it; null at the top level. */
  readonly parent: JinshuBlock | null;
  /** What holds the siblings, as an op's `start` or `end` names it: `doc`, a block, a column or a list item. */
  readonly holder: string;
  readonly top: JinshuBlock;
}

/** The rows of blocks a block holds, in reading order; a table, media or app block holds none to edit. */
export function childRows(block: JinshuBlock): { readonly holder: string; readonly blocks: readonly JinshuBlock[] }[] {
  switch (block.type) {
    case 'quote':
    case 'callout':
    case 'details':
      return [{ holder: block.id, blocks: block.blocks }];
    case 'columns':
      return block.columns.map(col => ({ holder: col.id, blocks: col.blocks }));
    case 'list':
      return block.items.flatMap(item => (item.blocks ? [{ holder: item.id, blocks: item.blocks }] : []));
    default:
      return [];
  }
}

const placesCache = new WeakMap<JinshuBlock, ReadonlyMap<string, BlockPlace>>();
const NO_PLACES: ReadonlyMap<string, BlockPlace> = new Map();

/** The places of the blocks inside `block`. An edit elsewhere keeps the block, and with it this. */
function placesIn(block: JinshuBlock): ReadonlyMap<string, BlockPlace> {
  if (childRows(block).length === 0) return NO_PLACES;
  const hit = placesCache.get(block);
  if (hit) return hit;
  const out = new Map<string, BlockPlace>();
  const visit = (parent: JinshuBlock) => {
    for (const { holder, blocks } of childRows(parent)) {
      blocks.forEach((child, index) => {
        out.set(child.id, { block: child, siblings: blocks, index, parent, holder, top: block });
        visit(child);
      });
    }
  };
  visit(block);
  placesCache.set(block, out);
  return out;
}

const topIndexes = new WeakMap<JinshuDocument, ReadonlyMap<string, number>>();

export function placeOf(doc: JinshuDocument, id: string): BlockPlace | null {
  const topId = topLevelBlockId(doc, id);
  if (topId === null) return null;
  let indexes = topIndexes.get(doc);
  if (!indexes) topIndexes.set(doc, (indexes = new Map(doc.blocks.map((block, index) => [block.id, index]))));
  const index = indexes.get(topId);
  if (index === undefined) return null;
  const top = doc.blocks[index];
  return id === topId ? { block: top, siblings: doc.blocks, index, parent: null, holder: 'doc', top } : (placesIn(top).get(id) ?? null);
}

/** Where a list item is. */
export interface ItemPlace {
  readonly item: ListItem;
  /** The (sub)list it is in, itself at `index`. */
  readonly list: ListBlock;
  readonly index: number;
  /** The item it is nested in, when there is one. */
  readonly up: string | null;
  readonly top: JinshuBlock;
}

const itemsCache = new WeakMap<JinshuBlock, ReadonlyMap<string, ItemPlace>>();

/** The places of the items of `block`, a list or a block with lists somewhere in it. */
function itemsIn(block: JinshuBlock): ReadonlyMap<string, ItemPlace> {
  const hit = itemsCache.get(block);
  if (hit) return hit;
  const out = new Map<string, ItemPlace>();
  const visit = (held: JinshuBlock, up: string | null) => {
    if (held.type === 'list') held.items.forEach((item, index) => {
      out.set(item.id, { item, list: held, index, up, top: block });
      for (const child of item.blocks ?? []) visit(child, child.type === 'list' ? item.id : null);
    });
    else for (const { blocks } of childRows(held)) for (const child of blocks) visit(child, null);
  };
  visit(block, null);
  itemsCache.set(block, out);
  return out;
}

export function itemPlaceOf(doc: JinshuDocument, id: string): ItemPlace | null {
  const top = placeOf(doc, topLevelBlockId(doc, id) ?? '')?.block;
  return (top && itemsIn(top).get(id)) ?? null;
}

/** The items around `id`, itself first when it is one. */
function itemsAround(doc: JinshuDocument, id: string): readonly ItemPlace[] {
  const item = itemPlaceOf(doc, id);
  const at = placeOf(doc, item ? item.list.id : id);
  const up = at?.parent ? (at.parent.type === 'list' ? at.holder : at.parent.id) : null;
  return [...(item ? [item] : []), ...(up === null ? [] : itemsAround(doc, up))];
}

/** Blocks, or items of a list, selected together: a run of siblings, from the one it began at to the one it reached. */
export interface PickEnds {
  readonly anchor: string;
  readonly head: string;
}

export interface PickedRun {
  /** An item stands here as a list of it alone, by the item's id. */
  readonly blocks: readonly JinshuBlock[];
  readonly ids: ReadonlySet<string>;
  readonly siblings: readonly JinshuBlock[];
  readonly from: number;
  readonly to: number;
  /** The end that moves, and the one that stays. */
  readonly headAt: number;
  readonly anchorAt: number;
  readonly parent: JinshuBlock | null;
  /** The list whose items these are. */
  readonly list?: ListBlock;
  /** What a step out selects: the block around them, or the item around items. */
  readonly around: string | null;
}

const aloneCache = new WeakMap<ListBlock, readonly ListBlock[]>();
/** Each item of `list` as a list of it alone. */
function alone(list: ListBlock): readonly ListBlock[] {
  let each = aloneCache.get(list);
  if (!each) aloneCache.set(list, (each = list.items.map(item => ({ id: item.id, type: 'list', style: list.style, items: [item] }))));
  return each;
}

/** The run of `pick`; two that do not sit together count as the items of one list around them, else as the top-level blocks. Null once one is gone. */
export function pickedRun(doc: JinshuDocument, pick: PickEnds): PickedRun | null {
  let [a, b] = [placeOf(doc, pick.anchor), placeOf(doc, pick.head)];
  if (!a || !b || a.siblings !== b.siblings) {
    const heads = itemsAround(doc, pick.head);
    for (const item of itemsAround(doc, pick.anchor)) {
      const head = heads.find(({ list }) => list === item.list);
      if (head) return { ...runOf(alone(item.list), item.index, head.index), parent: item.list, list: item.list, around: item.up ?? item.list.id };
    }
    const top = (id: string) => placeOf(doc, topLevelBlockId(doc, id) ?? '');
    [a, b] = [top(pick.anchor), top(pick.head)];
  }
  return a && b && { ...runOf(a.siblings, a.index, b.index), parent: a.parent, around: a.parent?.type === 'list' ? a.holder : a.parent?.id ?? null };
}

function runOf(siblings: readonly JinshuBlock[], anchorAt: number, headAt: number) {
  const [from, to] = anchorAt < headAt ? [anchorAt, headAt] : [headAt, anchorAt];
  const blocks = siblings.slice(from, to + 1);
  return { blocks, ids: new Set(blocks.map(block => block.id)), siblings, from, to, anchorAt, headAt };
}

/** Whether `id` is `block` or a block inside it. */
export function holdsBlock(block: JinshuBlock, id: string | null): boolean {
  return id !== null && (block.id === id || placesIn(block).has(id));
}

/** The list a (sub)list belongs to as one editable list: the outermost of the lists nested in it. */
export function rootList(doc: JinshuDocument, list: ListBlock): ListBlock {
  let root = list;
  for (;;) {
    const parent = placeOf(doc, root.id)?.parent;
    if (parent?.type !== 'list') return root;
    root = parent;
  }
}

const noText = (blocks: readonly JinshuBlock[]) => blocks.every(block => block.type === 'paragraph' && plainText(block.runs).trim() === '');

/** A list, quote, callout or toggle with nothing in it: what a person leaves when they change their mind. */
export function isBlank(block: JinshuBlock): boolean {
  switch (block.type) {
    case 'list':
      return block.items.length === 1 && plainText(block.items[0].runs).trim() === '' && !block.items[0].blocks?.length;
    case 'quote':
      return block.blocks.length <= 1 && noText(block.blocks);
    case 'callout':
      return !plainText(block.title ?? []).trim() && block.blocks.length <= 1 && noText(block.blocks);
    case 'details':
      return !plainText(block.summary).trim() && block.blocks.length <= 1 && noText(block.blocks);
    case 'code':
      return block.code.trim() === '' && !block.filename;
    default:
      return false;
  }
}
