import { holdingsOf } from './holdings.ts';
import { hashString, list } from './helpers.ts';
import type { JinshuBlock, ListBlock, ListItem } from './types.ts';

/** Items take their new list's style. A task keeps its own list, even without a tick. */
export function listsWithItems(outer: ListBlock, items: readonly ListItem[], incoming: readonly JinshuBlock[], taken: (id: string) => boolean): ListBlock[] {
  const tasks = new Map<string, ListBlock>();
  for (const block of incoming) {
    if (outer.style !== 'task' && block.type === 'list' && block.style === 'task') {
      for (const item of block.items) tasks.set(item.id, block);
    }
  }
  if (!tasks.size) return [{ ...outer, items }];
  const parts: ListBlock[] = [];
  const used = new Set(incoming.flatMap(block => {
    const held = holdingsOf(block);
    return [...held.ids, ...held.rows, ...held.atoms.map(atom => atom.id)];
  }));
  let count = 0;
  for (let from = 0, end; from < items.length; from = end) {
    const task = tasks.get(items[from].id);
    end = from + 1;
    while (end < items.length && tasks.get(items[end].id) === task) end++;
    const group = items.slice(from, end);
    if (task) parts.push({ ...task, items: group });
    else {
      // A page and its source must name the continuation alike when they apply the same op.
      let id = outer.id;
      if (count) {
        const base = 'l-' + hashString(outer.id + ':' + items[from - 1].id);
        id = base;
        for (let n = 1; used.has(id) || taken(id); n++) id = base + '-' + n;
        used.add(id);
      }
      const start = outer.style === 'ordered' ? (outer.start ?? 1) + count : undefined;
      parts.push(list(outer.style, group, { id, start }));
      count += group.length;
    }
  }
  return parts;
}
