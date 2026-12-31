import type { StatSize, StatTone } from './Stat';

export const statParts = {
  root: 'view',
  label: 'text',
  figure: 'view',
  value: 'text',
  unit: 'text',
  change: 'view',
  delta: 'view',
  deltaGlyph: 'vector',
  deltaText: 'text',
  deltaSpoken: 'text',
  description: 'text',
  chart: 'view',
  skeleton: 'view',
} as const;

/**
 * Label, figure, then the change and its note on one line, then the chart. The figure is the only
 * strong thing; the change takes its tone's color, an arrow and footnote size.
 */
export const statRecipe = {
  root: {
    base: 'min-w-0 gap-0.5',
  },
  label: {
    base: 'text-footnote font-medium text-muted',
  },
  figure: {
    base: 'flex-row flex-wrap items-baseline gap-x-1',
  },
  value: {
    base: 'font-semibold text-text tabular-nums',
    tight: 'tracking-tight',
    size: { sm: 'text-title', md: 'text-display' } satisfies Record<StatSize, string>,
  },
  unit: {
    base: 'font-medium text-muted',
    size: { sm: 'text-footnote', md: 'text-callout' } satisfies Record<StatSize, string>,
  },
  change: {
    base: 'flex-row flex-wrap items-center gap-x-1.5',
  },
  delta: {
    base: 'flex-row items-center gap-0.5',
    tone: { neutral: 'text-muted', positive: 'text-success', negative: 'text-danger' } satisfies Record<StatTone, string>,
  },
  deltaGlyph: {
    base: 'size-3',
  },
  deltaText: {
    base: 'text-footnote font-medium tabular-nums',
  },
  deltaSpoken: {
    base: 'sr-only',
  },
  description: {
    base: 'text-footnote text-muted',
  },
  chart: {
    base: 'self-stretch pt-1.5',
  },
  skeleton: {
    /** A line of the figure's own type, so it is as tall as the figure at any text size. */
    size: { sm: 'w-20', md: 'w-24' } satisfies Record<StatSize, string>,
    /** The change's line, about as long as an arrow and a percentage. */
    change: 'w-14',
  },
} as const;
