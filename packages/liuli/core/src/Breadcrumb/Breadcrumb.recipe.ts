export const breadcrumbParts = {
  root: 'view',
  item: 'view',
  link: 'button',
  label: 'text',
  separator: 'vector',
  icon: 'vector',
  still: 'view',
  measure: 'view',
} as const;

/**
 * A quiet line of levels: the ways back are muted and firm up under a pointer, the current page
 * is in the text colour and a heavier weight. A trail wider than its room folds its middle levels, and wraps by whole
 * levels only if it is still too wide.
 */
export const breadcrumbRecipe = {
  root: {
    base: 'flex-row flex-wrap items-center gap-y-1 self-stretch',
  },
  item: {
    base: 'flex-row items-center min-w-0',
  },
  link: {
    base: 'min-h-8 px-1.5 -mx-0.5 flex-row items-center rounded-control transition-colors duration-fast ease-standard hover:bg-text/5 active:bg-text/8 focus-visible:ring-2 focus-visible:ring-focus',
  },
  label: {
    base: 'text-footnote max-w-48 truncate',
    link: 'text-muted',
    plain: 'text-muted',
    current: 'font-medium text-text',
    // A level with no icon before it keeps the inset a way back has inside its button.
    inset: 'px-1',
  },
  icon: {
    base: 'size-4 shrink-0 me-1 text-muted',
  },
  /** A level that is not a way back, with its icon. */
  still: {
    base: 'flex-row items-center px-1 min-w-0',
  },
  /** The unread copy of the whole trail, laid out on one line only to be measured. */
  measure: {
    base: 'absolute top-0 start-0 h-0 overflow-hidden opacity-0 pointer-events-none flex-row items-center',
  },
  separator: {
    base: 'size-4 shrink-0 mx-0.5 text-faint',
  },
  /** The button after a level with a menu, tucked against its name. */
  switch: {
    base: '-ms-1',
    /** Its room in the measured copy. */
    room: 'w-8 h-8',
  },
  more: {
    // The button keeps its 32 px box for the finger and gives up the room beside its dots, so the chevrons sit evenly.
    base: '-mx-1',
  },
} as const;
