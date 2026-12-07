export const waterfallChartParts = {
  drawing: 'vector',
  target: 'view',
  reading: 'view',
} as const;

/**
 * Rises and falls in the two mark colours and totals in the series colour, each change floating from the
 * total before it; a dashed step joins one bar to the next at the total between them.
 */
export const waterfallChartRecipe = {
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
