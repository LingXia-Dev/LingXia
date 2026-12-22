/** The grip that moves a reorderable row, and the line that says where it went. */
export const reorderRecipe = {
  grip: {
    base: 'shrink-0 self-stretch w-10 items-center justify-center text-muted',
  },
  glyph: {
    base: 'size-4.5',
  },
  /** Read, never drawn: a live region announces a move made by keys or a reader. */
  status: {
    base: 'absolute size-px overflow-hidden opacity-0 pointer-events-none',
  },
} as const;
