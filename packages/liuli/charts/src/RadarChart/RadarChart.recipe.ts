import type { ChartSize } from '../Chart/Chart';

export const radarChartParts = {
  plot: 'view',
  web: 'view',
  drawing: 'vector',
  axisLabel: 'text',
  legend: 'ChartLegend',
  reading: 'view',
} as const;

/**
 * A square web centered in the plot, its spoke names round it on the square's own edge; each series is a
 * tinted shape with its own outline, so overlapping ones stay told apart.
 */
export const radarChartRecipe = {
  plot: {
    base: 'grow items-center justify-center py-2',
  },
  web: {
    base: 'relative max-w-full aspect-square',
    // The smallest web has no names: it is a glyph beside a figure.
    size: { xs: 'w-20', sm: 'w-48', md: 'w-72', lg: 'w-96' } satisfies Record<ChartSize, string>,
  },
  drawing: {
    // Shapes move to new data.
    base: 'absolute inset-0 motion-safe:transition-[d] duration-slow ease-standard',
  },
  axisLabel: {
    base: 'absolute max-w-24 text-center text-caption text-muted',
    selected: 'text-text font-semibold',
  },
  /** Centered under the web it names, not at the frame's start. */
  legend: {
    base: 'self-center justify-center',
  },
  reading: {
    base: 'sr-only',
  },
} as const;
