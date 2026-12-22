import type { ChartSize } from '../Chart/Chart';
import type { PieChartVariant } from './PieChart';

export const pieChartParts = {
  plot: 'view',
  drawing: 'vector',
  center: 'view',
  centerLabel: 'text',
  centerValue: 'text',
  legend: 'ChartLegend',
  reading: 'view',
} as const;

/**
 * The ring is as tall as the plot and centered; the figure for the whole, or for the chosen part,
 * sits in its hole. Parts are named in the legend under it, never on the ring.
 */
export const pieChartRecipe = {
  plot: {
    base: 'grow grid grid-cols-1 grid-rows-1 place-items-center',
  },
  drawing: {
    // Slices move to new data and to a choice.
    base: 'col-start-1 row-start-1 motion-safe:transition-[d] duration-slow ease-standard',
    // A vector keeps its own size until given one: the ring is as tall as the plot.
    size: { xs: 'size-16', sm: 'size-28', md: 'size-44', lg: 'size-60' } satisfies Record<ChartSize, string>,
  },
  center: {
    base: 'col-start-1 row-start-1 items-center',
    variant: { donut: '', pie: 'hidden' } satisfies Record<PieChartVariant, string>,
    // The hole's width at each plot height, less a margin; the smallest ring has no room for text.
    size: { xs: 'hidden', sm: 'max-w-14', md: 'max-w-22', lg: 'max-w-30' } satisfies Record<ChartSize, string>,
    // Words too large for the hole, under the ring.
    under: 'self-center max-w-full pt-2',
  },
  centerLabel: {
    base: 'max-w-full truncate text-caption text-muted',
  },
  centerValue: {
    base: 'text-callout font-semibold text-text tabular-nums',
    // The figure laid out unseen at its own width, to tell whether the words fit in the hole.
    ghost: 'absolute top-0 start-0 opacity-0 whitespace-nowrap',
  },
  /** Under the ring and as wide as a phone's list at most, so a part's name stays near its figures on a wide frame. */
  legend: {
    base: 'self-center w-full max-w-80',
  },
  reading: {
    base: 'sr-only',
  },
} as const;
