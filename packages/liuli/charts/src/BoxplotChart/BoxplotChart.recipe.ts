export const boxplotChartParts = {
  drawing: 'vector',
  target: 'view',
  reading: 'view',
} as const;

/**
 * One colour: the middle half as a tinted box with its outline, the median a firm line across it, whiskers
 * with caps to the rest, and outliers as dots. Groups not chosen step back to a faint tone.
 */
export const boxplotChartRecipe = {
  drawing: {
    base: 'absolute inset-0 w-full h-full object-fill motion-safe:transition-[d] duration-slow ease-standard',
  },
  target: {
    base: 'absolute inset-0',
  },
  reading: {
    base: 'sr-only',
  },
} as const;
