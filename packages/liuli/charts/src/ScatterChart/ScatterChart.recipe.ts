export const scatterChartParts = {
  drawing: 'vector',
  target: 'view',
  reading: 'view',
} as const;

/**
 * Dots in the series colours, a little see-through so a crowd shows its density; bubbles more so,
 * as they overlap more. The chosen point is ringed in the text colour.
 */
export const scatterChartRecipe = {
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
