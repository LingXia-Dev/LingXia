
/** `items` with the one at `fromIndex` moved to `toIndex`, as a list's `onReorder` reports it: `order.set(reorder(order.value, event))`. */
export function reorder<T>(items: readonly T[], { fromIndex, toIndex }: { readonly fromIndex: number; readonly toIndex: number }): T[] {
  const next = items.slice();
  const [item] = next.splice(fromIndex, 1);
  next.splice(toIndex, 0, item as T);
  return next;
}
