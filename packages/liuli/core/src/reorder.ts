import type { ReorderEvent } from '@lingxia/view';

/** `items` with the one at `from` moved to `to`, as a list's `onReorder` reports it: `order.set(reorder(order.value, event))`. */
export function reorder<T>(items: readonly T[], { from, to }: Pick<ReorderEvent, 'from' | 'to'>): T[] {
  const next = items.slice();
  const [item] = next.splice(from, 1);
  next.splice(to, 0, item as T);
  return next;
}
