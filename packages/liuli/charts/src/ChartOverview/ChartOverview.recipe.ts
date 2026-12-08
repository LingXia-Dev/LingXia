export const chartOverviewParts = {
  root: 'view',
  strip: 'view',
  outside: 'view',
  frame: 'view',
} as const;

/** The whole series small, the rows outside the window veiled, and the range under it. */
export const chartOverviewRecipe = {
  root: {
    base: 'self-stretch gap-1',
  },
  strip: {
    base: 'relative self-stretch overflow-hidden rounded-segment',
  },
  outside: {
    base: 'absolute top-0 bottom-0 bg-surface/70',
  },
  frame: {
    base: 'absolute top-0 bottom-0 rounded-segment border border-accent',
  },
} as const;
