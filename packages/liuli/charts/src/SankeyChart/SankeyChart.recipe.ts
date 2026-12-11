import type { ChartSize } from '../Chart/Chart';

export const sankeyChartParts = {
  plot: 'view',
  drawing: 'vector',
  name: 'view',
  nameText: 'text',
  nameValue: 'text',
  target: 'view',
  reading: 'view',
} as const;

/**
 * Stages as solid bars in their colors, flows as tinted bands from their source's color; each stage's
 * name over its amount, the name alone for a short stage; the first and last columns' names in gutters outside
 * their bars, a middle column's after its bar on a backing over the bands.
 */
export const sankeyChartRecipe = {
  plot: {
    base: 'self-stretch relative',
    size: { xs: 'h-16', sm: 'h-44', md: 'h-64', lg: 'h-80' } satisfies Record<ChartSize, string>,
  },
  drawing: {
    base: 'absolute inset-0',
  },
  name: {
    base: 'absolute items-start',
    // The first column's names end at a gutter before their bars.
    start: 'items-end',
    // A middle column's name sits over the bands it starts, on the plot's surface.
    backed: 'rounded-segment bg-surface/90 px-1',
    // The gutter ghosts measure a name and its amount on one line.
    row: 'flex-row items-baseline gap-1',
    // Measures the longest name in the last column, for the gutter it takes.
    ghost: 'top-0 start-0 opacity-0',
  },
  nameText: {
    base: 'shrink text-caption text-text truncate',
    selected: 'font-semibold',
  },
  nameValue: {
    base: 'text-caption text-muted tabular-nums',
  },
  target: {
    base: 'absolute inset-0',
  },
  reading: {
    base: 'sr-only',
  },
} as const;
