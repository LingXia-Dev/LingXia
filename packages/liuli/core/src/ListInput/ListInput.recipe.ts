export const listInputParts = {
  root: 'view',
  list: 'view',
  rows: 'view',
  row: 'view',
  controls: 'view',
  headings: 'view',
  heading: 'text',
  cell: 'view',
  add: 'view',
} as const;

/** Rows of the app's own controls, each with a remove button at its end, over a button that adds one. */
export const listInputRecipe = {
  root: {
    base: 'gap-2',
  },
  list: {
    base: 'gap-2',
  },
  /** Reorderable rows, apart from the headings so only rows move; spaced as the list is. */
  rows: {
    base: 'gap-2',
  },
  /** The remove button sits level with the row's first line of controls. */
  row: {
    base: 'flex-row items-start gap-1',
  },
  controls: {
    base: 'grow shrink basis-0 min-w-0',
    columns: 'flex-row items-start gap-2',
  },
  /** Over the rows, the list's gap below them as a label's: one heading per column, then a remove button's width, built as a row is so each heading sits over its column. */
  headings: {
    base: 'flex-row items-start gap-1',
    // The remove button's width only: the row is as tall as its headings.
    remove: 'shrink-0 h-0 overflow-hidden opacity-0',
    /** A grip's width, the reorder grip's own. */
    grip: 'shrink-0 w-10',
  },
  heading: {
    base: 'self-stretch text-footnote font-medium text-muted text-start truncate',
  },
  /** A column's cell: its share of the row, however wide its control would be on its own. */
  cell: {
    base: 'shrink basis-0 min-w-0',
  },
  add: {
    base: 'flex-row',
  },
} as const;
