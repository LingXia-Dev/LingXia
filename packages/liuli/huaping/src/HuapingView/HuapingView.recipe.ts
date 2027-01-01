export const huapingViewParts = {
  root: 'view',
  board: 'view',
  zoom: 'view',
  lost: 'view',
} as const;

/** The drawing brings its own paper color; the reader adds only its zoom buttons. */
export const huapingViewRecipe = {
  root: { base: 'relative overflow-hidden min-h-0 min-w-0 w-full' },
  board: { base: 'absolute inset-0', link: 'cursor-pointer', pan: 'cursor-grab', panning: 'cursor-grabbing' },
  zoom: { base: 'absolute bottom-3 end-3' },
  lost: { base: 'absolute top-3 inset-x-3 flex-row flex-wrap items-center gap-2 ps-3 pe-1 py-1 rounded-container border border-line bg-surface-overlay shadow-raised', text: 'grow shrink text-callout text-text' },
} as const;
