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
 * Stages as solid bars in their colours, flows as tinted bands from their source's colour; each stage's
 * name over its amount after its bar, on one line for a short stage; the last column's names in a gutter at the plot's end.
 */
export const sankeyChartRecipe = {
  plot: {
    base: 'self-stretch relative',
    size: { xs: 'h-24', sm: 'h-44', md: 'h-64', lg: 'h-80' } satisfies Record<ChartSize, string>,
  },
  drawing: {
    base: 'absolute inset-0',
  },
  name: {
    base: 'absolute items-start',
    // A stage too short for two lines keeps its name and amount on one.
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
