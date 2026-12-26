export const treemapChartParts = {
  plot: 'view',
  group: 'view',
  groupName: 'text',
  tile: 'view',
  name: 'text',
  amount: 'text',
} as const;

/**
 * Tiles tinted and outlined in their group's color, a hairline apart, the chosen one firmer and the rest fainter;
 * a tile names itself in its top corner once it is large enough, its amount under the name once taller.
 */
export const treemapChartRecipe = {
  plot: {
    base: 'relative flex-1 self-stretch',
  },
  group: {
    base: 'absolute px-1.5 pt-0.5',
  },
  groupName: {
    base: 'text-caption font-semibold text-muted truncate',
  },
  tile: {
    base: 'absolute items-start justify-start rounded-segment px-1.5 py-1 overflow-hidden motion-safe:transition-[background-color,border-color] duration-slow ease-standard',
    pressable: 'focus-visible:ring-2 ring-focus',
  },
  name: {
    base: 'max-w-full text-caption text-text truncate',
    selected: 'font-semibold',
    /** Cut or past the tile's foot: kept laid out, unseen. */
    unfit: 'opacity-0',
  },
  amount: {
    base: 'max-w-full text-caption text-muted tabular-nums truncate',
    unfit: 'opacity-0',
  },
} as const;
