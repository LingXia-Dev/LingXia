export const paginationParts = {
  root: 'view',
  pages: 'view',
  page: 'button',
  pageLabel: 'text',
  gap: 'view',
  position: 'text',
  jump: 'view',
  jumpBox: 'view',
  jumpInput: 'input',
  jumpCount: 'text',
  sized: 'view',
  size: 'view',
  controls: 'view',
} as const;

/**
 * Ghost arrows around either a row of page numbers, the current one on a soft accent fill, or
 * the position in tabular figures. Nothing moves as the page changes: every number keeps its width.
 */
export const paginationRecipe = {
  root: {
    // As wide as its row, so it can tell whether the page numbers fit.
    base: 'flex-row items-center gap-1 self-stretch',
  },
  pages: {
    base: 'flex-row items-center gap-1',
  },
  page: {
    base: 'h-control-md min-w-control-md px-2 items-center justify-center rounded-control transition-colors duration-fast ease-standard focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2',
    idle: 'hover:bg-text/5 active:bg-text/8',
    current: 'bg-accent-soft',
  },
  pageLabel: {
    base: 'text-body text-text tabular-nums',
    current: 'font-semibold text-on-accent-soft',
  },
  gap: {
    // Three dots drawn as a mark, centered on the digits' height; a typed ellipsis sits on the baseline.
    base: 'w-6 h-control-md items-center justify-center text-muted',
    icon: 'size-4',
  },
  position: {
    base: 'min-w-16 px-2 text-center text-body text-text tabular-nums',
  },
  /** A field's box as wide as four digits, and the count after it: "[ 3 ] / 120". */
  jump: {
    base: 'flex-row items-center gap-2 px-1',
  },
  jumpBox: {
    base: 'w-16 px-2',
  },
  jumpInput: {
    base: 'text-center tabular-nums',
  },
  jumpCount: {
    base: 'text-body text-muted tabular-nums',
  },
  /** With a page-size choice: the choice at the start, the arrows at the end, wrapping under it when narrow. */
  sized: {
    base: 'flex-row flex-wrap items-center justify-between gap-x-4 gap-y-2 self-stretch',
  },
  size: {
    base: 'w-24',
  },
  controls: {
    base: 'flex-row items-center justify-end gap-1 grow',
  },
} as const;
