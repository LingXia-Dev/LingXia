export const candlestickChartParts = {
  drawing: 'vector',
  target: 'view',
  reading: 'view',
} as const;

/**
 * Rising periods in one mark colour and falling ones in the other, each a filled body on a hairline wick;
 * volume as quiet bars along the foot. The chosen period is marked by a dashed line through it.
 */
export const candlestickChartRecipe = {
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
