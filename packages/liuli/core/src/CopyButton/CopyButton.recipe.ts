export const copyButtonParts = {
  root: 'view',
  bubble: 'view',
  bubbleText: 'text',
} as const;

/** The button is Button's or IconButton's; the bubble is Tooltip's, above it, so it covers the page and never what was copied. */
export const copyButtonRecipe = {
  root: {
    base: 'shrink-0',
  },
  bubble: {
    base: 'mb-1 max-w-64 px-3 py-2 rounded-control bg-text shadow-raised transition duration-fast ease-standard starting:opacity-0 exit:opacity-0 motion-safe:starting:translate-y-1',
  },
  bubbleText: {
    base: 'text-footnote text-surface',
  },
} as const;
