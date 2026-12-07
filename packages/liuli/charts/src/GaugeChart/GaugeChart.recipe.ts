import type { ChartSize } from '../Chart/Chart';

export const gaugeChartParts = {
  plot: 'view',
  dial: 'view',
  drawing: 'vector',
  figure: 'view',
  value: 'text',
  of: 'text',
  ends: 'view',
  rings: 'view',
  key: 'view',
  bullets: 'view',
  bullet: 'view',
  track: 'view',
  range: 'view',
  measure: 'view',
  target: 'view',
  reading: 'view',
} as const;

/**
 * A measure in its colour over a quiet track, narrower over ranges so they show at its edges: a half dial with its figure in the middle and its ends under
 * it, rings round one centre with a key beside them, or bars on shaded ranges with a target tick. Ranges
 * go from faint to firm, so they read without colour.
 */
export const gaugeChartRecipe = {
  plot: {
    base: 'self-stretch items-center',
  },
  dial: {
    base: 'items-stretch max-w-full',
    size: { xs: 'w-24', sm: 'w-44', md: 'w-64', lg: 'w-80' } satisfies Record<ChartSize, string>,
  },
  dialArt: {
    base: 'relative self-stretch',
  },
  drawing: {
    base: 'absolute inset-0',
  },
  figure: {
    // The figure sits in the bowl of the dial, its baseline near the centre.
    base: 'absolute start-0 end-0 bottom-0 items-center',
  },
  value: {
    base: 'font-semibold text-text tabular-nums',
    size: { xs: 'text-footnote', sm: 'text-callout', md: 'text-title', lg: 'text-display' } satisfies Record<ChartSize, string>,
  },
  of: {
    base: 'text-caption text-muted tabular-nums',
  },
  ends: {
    base: 'relative self-stretch h-5 mt-1',
  },
  end: {
    base: 'absolute top-0 text-caption text-muted tabular-nums',
  },
  rings: {
    base: 'flex-row items-center gap-5',
  },
  ringArt: {
    base: 'relative shrink-0',
    size: { xs: 'size-16', sm: 'size-28', md: 'size-40', lg: 'size-52' } satisfies Record<ChartSize, string>,
  },
  key: {
    base: 'shrink gap-3',
  },
  keyItem: {
    base: 'flex-row items-start gap-2',
  },
  swatch: {
    base: 'size-2.5 mt-1 rounded-full',
  },
  keyWords: {
    base: 'shrink',
  },
  keyName: {
    base: 'text-footnote text-text',
  },
  keyValue: {
    base: 'text-footnote text-muted tabular-nums',
  },
  bullets: {
    base: 'self-stretch gap-4',
  },
  bullet: {
    base: 'self-stretch gap-1',
  },
  head: {
    base: 'flex-row items-baseline justify-between gap-3',
  },
  track: {
    base: 'relative self-stretch justify-center rounded-segment overflow-hidden bg-surface-sunken',
    size: { xs: 'h-3', sm: 'h-4', md: 'h-5', lg: 'h-6' } satisfies Record<ChartSize, string>,
  },
  range: {
    base: 'absolute top-0 bottom-0',
  },
  measure: {
    // A narrower bar over the ranges, so the band under it shows at both edges.
    base: 'h-1/2 rounded-segment',
  },
  motion: {
    base: 'motion-safe:transition-[width] duration-slow ease-standard',
  },
  target: {
    base: 'absolute top-0.5 bottom-0.5 w-0.5 -ms-px rounded-full bg-text',
  },
  reading: {
    base: 'sr-only',
  },
} as const;
