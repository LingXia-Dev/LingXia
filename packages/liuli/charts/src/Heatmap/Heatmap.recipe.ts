import type { ChartSize } from '../Chart/Chart';

export const heatmapParts = {
  grid: 'view',
  rowNames: 'view',
  rowName: 'text',
  body: 'view',
  columnNames: 'view',
  columnName: 'text',
  cells: 'view',
  drawing: 'vector',
  key: 'view',
  keyLabel: 'text',
  keySwatch: 'view',
  reading: 'view',
} as const;

/**
 * Square cells in one color's shades, the gutters between them the only lines; row names down the start,
 * column names along the top, and a key of the shades under it; on a wide frame the cells and the key center.
 */
export const heatmapRecipe = {
  grid: {
    // Cells past their widest leave the rest of the row to either side, not all at the end.
    base: 'flex-row items-end justify-center gap-2 max-w-full',
  },
  rowNames: {
    // Names of equal height spread evenly sit at each row's middle; the top pad clears the column names.
    base: 'justify-around self-stretch pt-5',
  },
  rowName: {
    base: 'text-caption text-muted text-end leading-none',
  },
  body: {
    base: 'grow min-w-0 gap-1',
    // The widest the cells grow; past it they stay this size.
    size: { xs: 'max-w-48', sm: 'max-w-80', md: 'max-w-144', lg: 'max-w-192' } satisfies Record<ChartSize, string>,
  },
  columnNames: {
    base: 'flex-row h-4',
  },
  columnName: {
    // A calendar's month starts over its week; a matrix's name sits over its column.
    base: 'grow basis-0 min-w-0 text-caption text-muted leading-none overflow-visible whitespace-nowrap',
    centered: 'text-center',
  },
  cells: {
    base: 'relative w-full',
  },
  drawing: {
    base: 'absolute inset-0',
  },
  key: {
    // Under the centered cells, not in the frame's far corner.
    base: 'flex-row items-center gap-1 self-center',
  },
  keyLabel: {
    base: 'text-caption text-muted px-1',
  },
  keySwatch: {
    base: 'size-3',
  },
  reading: {
    base: 'sr-only',
  },
} as const;
