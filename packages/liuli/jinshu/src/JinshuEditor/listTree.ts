/** A list as the editor works on it: every item of it and of the lists nested in its items, as rows. */
import { listsWithItems } from '../schema/listItems';
import { newBlockId } from '../schema/helpers';
import type { Inline, JinshuBlock, ListBlock, ListItem, ListStyle } from '../schema/types';

/** An item: its depth, the (sub)list that holds it at `index`, and the row of the item it is nested in. */
export interface ListRow {
  readonly item: ListItem;
  readonly depth: number;
  readonly list: ListBlock;
  readonly index: number;
  readonly up: ListRow | null;
}

const rowsCache = new WeakMap<ListBlock, readonly ListRow[]>();

/** Every item of `list` and of the lists nested in its items, in reading order. */
export function listRows(list: ListBlock): readonly ListRow[] {
  const hit = rowsCache.get(list);
  if (hit) return hit;
  const out: ListRow[] = [];
  const visit = (l: ListBlock, depth: number, up: ListRow | null) =>
    l.items.forEach((item, index) => {
      const row: ListRow = { item, depth, list: l, index, up };
      out.push(row);
      for (const child of item.blocks ?? []) if (child.type === 'list') visit(child, depth + 1, row);
    });
  visit(list, 0, null);
  rowsCache.set(list, out);
  return out;
}

/** Whether `id` is `item` or an item of a list nested in it. */
export const holdsItem = (item: ListItem, id: string): boolean =>
  item.id === id || (item.blocks?.some(child => child.type === 'list' && child.items.some(inner => holdsItem(inner, id))) ?? false);

const withChildren = (item: ListItem, blocks: readonly JinshuBlock[]): ListItem => {
  const { blocks: _blocks, ...rest } = item;
  return blocks.length > 0 ? { ...rest, blocks } : rest;
};

/** An item as a list of `style` holds it: only a task keeps its box. */
const asStyle = (item: ListItem, style: ListStyle): ListItem => {
  if (style === 'task' || item.checked === undefined) return item;
  const { checked: _checked, ...rest } = item;
  return rest;
};

/** `root` with its (sub)list `id` replaced by what `f` makes of it; a sublist left empty leaves its item. */
export function editList(root: ListBlock, id: string, f: (list: ListBlock) => ListBlock): ListBlock {
  if (root.id === id) return f(root);
  return {
    ...root,
    items: root.items.map(item =>
      item.blocks
        ? withChildren(item, item.blocks.flatMap((child): JinshuBlock[] => {
            if (child.type !== 'list') return [child];
            const next = editList(child, id, f);
            return next.items.length > 0 ? [next] : [];
          }))
        : item,
    ),
  };
}

/** Appends `items` to the last nested list of `item`, or to a new one of `style`. */
function nestInto(item: ListItem, items: readonly ListItem[], style: ListStyle): ListItem {
  const own = item.blocks ?? [];
  const last = own[own.length - 1];
  const added = listOf(items, style);
  if (last?.type !== 'list') return withChildren(item, [...own, added]);
  return withChildren(item, [...own.slice(0, -1), ...listsWithItems(last, [...last.items, ...added.items], [added], () => false)]);
}

/** Items `index` to `to` of a (sub)list moved under the item above them. */
export function indentRow(root: ListBlock, { list, index }: Pick<ListRow, 'list' | 'index'>, to = index): ListBlock {
  return editList(root, list.id, l => ({
    ...l,
    items: [...l.items.slice(0, index - 1), nestInto(l.items[index - 1], l.items.slice(index, to + 1), l.style), ...l.items.slice(to + 1)],
  }));
}

/** Items `index` to `to` of a nested list moved out to follow the item they were nested in; the items below become the last one's own. */
export function outdentRow(root: ListBlock, { list, index, up }: ListRow, taken: (id: string) => boolean, to = index): readonly JinshuBlock[] {
  if (!up) return [root];
  const kids = up.item.blocks ?? [];
  const below = list.items.slice(to + 1);
  const at = kids.findIndex(child => child.id === list.id);
  const out = list.items.slice(index, to + 1);
  const last = out.length - 1;
  if (below.length) out[last] = nestInto(out[last], below, list.style);
  if (at + 1 < kids.length) out[last] = withChildren(out[last], [...(out[last].blocks ?? []), ...kids.slice(at + 1)]);
  const above = list.items.slice(0, index);
  const left = kids.slice(0, at);
  if (above.length) left.push({ ...list, items: above });
  const parent = withChildren(up.item, left);
  const moved = above.length ? listOf(out, list.style) : { ...list, items: out };
  return placeItems(root, up.list, up.index, [parent, ...out], [moved], taken);
}

/** Replace an item with the items that now stand there, keeping the lists around them. */
export function placeItems(root: ListBlock, list: ListBlock, index: number, placed: readonly ListItem[], incoming: readonly JinshuBlock[], taken: (id: string) => boolean) {
  const items = [...list.items.slice(0, index), ...placed, ...list.items.slice(index + 1)];
  return placeInList(root, list.id, 0, list.items.length - 1, listsWithItems(list, items, incoming, taken));
}

/** `items` as items of a list of `style` by itself. */
export const listOf = (items: readonly ListItem[], style: ListStyle): ListBlock => ({
  id: newBlockId('l'), type: 'list', style, items: items.map(item => (style === 'task' && item.checked === undefined ? { ...item, checked: false } : asStyle(item, style))),
});

/** `root` with items `from` to `to` of its (sub)list `id` taken out and `blocks` in their place, between what is left of the list. */
export function placeInList(root: ListBlock, id: string, from: number, to: number, blocks: readonly JinshuBlock[]): readonly JinshuBlock[] {
  const parts = (l: ListBlock): JinshuBlock[] => {
    const { start: _start, ...rest } = l;
    return [
      ...(from > 0 ? [{ ...l, items: l.items.slice(0, from) }] : []),
      ...blocks,
      ...(to < l.items.length - 1 ? [{ ...rest, id: newBlockId('l'), items: l.items.slice(to + 1) }] : []),
    ];
  };
  if (root.id === id) return parts(root);
  const visit = (l: ListBlock): ListBlock => ({
    ...l,
    items: l.items.map(item => (item.blocks ? { ...item, blocks: item.blocks.flatMap(child => (child.type !== 'list' ? [child] : child.id === id ? parts(child) : [visit(child)])) } : item)),
  });
  return [visit(root)];
}

/** `root` cut open at items `from` to `to` of its (sub)list `id`, `blocks` between the two sides; what was nested below them comes out as far as it must. */
export function placeOutOfList(root: ListBlock, id: string, from: number, to: number, blocks: readonly JinshuBlock[]): readonly JinshuBlock[] {
  const cut = (l: ListBlock): { readonly above: ListBlock | null; readonly below: readonly JinshuBlock[] } | null => {
    const upTo = (items: readonly ListItem[]) => (items.length > 0 ? { ...l, items } : null);
    const onFrom = (items: readonly ListItem[]) => (items.length > 0 ? [listOf(items, l.style)] : []);
    if (l.id === id) return { above: upTo(l.items.slice(0, from)), below: onFrom(l.items.slice(to + 1)) };
    for (const [index, item] of l.items.entries()) {
      for (const [at, child] of (item.blocks ?? []).entries()) {
        const inner = child.type === 'list' ? cut(child) : null;
        if (!inner) continue;
        const kept = [...item.blocks!.slice(0, at), ...(inner.above ? [inner.above] : [])];
        return {
          above: upTo([...l.items.slice(0, index), withChildren(item, kept)]),
          below: joined([...inner.below, ...item.blocks!.slice(at + 1), ...onFrom(l.items.slice(index + 1))]),
        };
      }
    }
    return null;
  };
  const sides = cut(root)!;
  return [...(sides.above ? [sides.above] : []), ...blocks, ...sides.below];
}

/** `blocks` with lists of one style that stand together as one. */
const joined = (blocks: readonly JinshuBlock[]): readonly JinshuBlock[] =>
  blocks.reduce<readonly JinshuBlock[]>((out, block) => {
    const last = out[out.length - 1];
    return block.type === 'list' && last?.type === 'list' && last.style === block.style ? [...out.slice(0, -1), { ...last, items: [...last.items, ...block.items] }] : [...out, block];
  }, []);

/**
 * Item `id` of (sub)list `listId` keeps `before`, and `next` takes the line below it. What the item holds goes on
 * under the words that stood over it: under `next` when it has any, else `next` starts the item's nested list.
 */
export function splitItem(root: ListBlock, listId: string, id: string, before: readonly Inline[], next: ListItem): ListBlock {
  return editList(root, listId, l => ({
    ...l,
    items: l.items.flatMap((item): ListItem[] => {
      if (item.id !== id) return [item];
      const [first, ...others] = item.blocks ?? [];
      if (next.runs.length > 0 || first?.type !== 'list') return [withChildren({ ...item, runs: before }, []), withChildren(next, item.blocks ?? [])];
      const child = first.style === 'task' ? { ...next, checked: false } : asStyle(next, first.style);
      return [{ ...item, runs: before, blocks: [{ ...first, items: [child, ...first.items] }, ...others] }];
    }),
  }));
}

/** Items `index` to `to` moved one place among the items of their own list; null at the end they are moved towards. */
export function shiftRow(root: ListBlock, { list, index }: Pick<ListRow, 'list' | 'index'>, step: -1 | 1, to = index): ListBlock | null {
  const beside = step < 0 ? index - 1 : to + 1;
  if (beside < 0 || beside >= list.items.length) return null;
  return editList(root, list.id, l => {
    const items = [...l.items];
    const [item] = items.splice(beside, 1);
    items.splice(step < 0 ? to : index, 0, item);
    return { ...l, items };
  });
}
