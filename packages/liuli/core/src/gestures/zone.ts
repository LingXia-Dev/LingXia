/**
 * Which cell of a grid over the element a point is in: where a hold, a double tap or a swipe
 * began. `column` counts from the reading direction's start, so in a right-to-left page column 0
 * is on the right; pointer coordinates themselves are never mirrored.
 */
export function zone(
  at: { x: number; y: number; width: number; height: number },
  grid: { columns?: number; rows?: number; direction?: 'ltr' | 'rtl' },
): { column: number; row: number } {
  const columns = Math.max(1, Math.floor(grid.columns ?? 1));
  const rows = Math.max(1, Math.floor(grid.rows ?? 1));
  const cell = (value: number, size: number, count: number) =>
    size > 0 ? Math.min(count - 1, Math.max(0, Math.floor((value / size) * count))) : 0;
  const column = cell(at.x, at.width, columns);
  return { column: grid.direction === 'rtl' ? columns - 1 - column : column, row: cell(at.y, at.height, rows) };
}

/**
 * The start of a zoomed range that keeps the point at fraction `at` of the view where it is, for
 * a chart's pinch: the range shows `start` to `start + 1 / scale` of the whole, and the result is
 * the start at `next`, kept inside the whole.
 */
export function zoomAbout(at: number, start: number, scale: number, next: number): number {
  const under = start + at / scale;
  return Math.min(Math.max(0, 1 - 1 / next), Math.max(0, under - at / next));
}
