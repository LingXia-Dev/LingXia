import type { ChartSize } from '../Chart/Chart';

export const funnelChartParts = {
  stages: 'view',
  stage: 'view',
  head: 'view',
  name: 'text',
  count: 'text',
  track: 'view',
  bar: 'view',
  step: 'view',
  neck: 'vector',
  kept: 'text',
} as const;

/**
 * One colour throughout: each stage a centred bar as wide as its count against the widest, its name and
 * count above it; between two stages a faint neck from one width to the next, the share kept written on it.
 */
export const funnelChartRecipe = {
  stages: {
    base: 'self-stretch',
  },
  stage: {
    base: 'self-stretch',
    pressable: 'rounded-control focus-visible:ring-2 ring-focus',
  },
  head: {
    base: 'flex-row items-baseline justify-between gap-3 mb-1',
  },
  name: {
    base: 'shrink text-footnote text-text truncate',
    selected: 'font-semibold',
  },
  count: {
    base: 'text-footnote text-muted tabular-nums',
  },
  track: {
    base: 'self-stretch items-center',
    size: { xs: 'h-3', sm: 'h-5', md: 'h-7', lg: 'h-9' } satisfies Record<ChartSize, string>,
  },
  bar: {
    base: 'h-full rounded-segment',
  },
  motion: {
    base: 'motion-safe:transition-[width,background-color] duration-slow ease-standard',
  },
  step: {
    base: 'self-stretch h-6 items-center justify-center',
  },
  neck: {
    base: 'absolute inset-0',
  },
  kept: {
    base: 'text-caption text-muted tabular-nums',
  },
} as const;
