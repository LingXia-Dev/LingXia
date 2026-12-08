export const transferListParts = {
  root: 'view',
  pane: 'view',
  header: 'view',
  title: 'text',
  count: 'text',
  search: 'SearchField',
  scroll: 'scroll',
  list: 'CheckboxList',
  empty: 'text',
  moves: 'view',
  move: 'IconButton',
} as const;

/**
 * Two outlined panes, what can be chosen and what is chosen, with the buttons that move checked items
 * between them: side by side on a wide screen with the buttons in a column between, stacked on a phone
 * with the buttons in a row between. Each pane scrolls on its own at a fixed height, so both stay in reach.
 */
export const transferListRecipe = {
  root: {
    base: 'gap-3',
    wide: 'flex-row items-stretch',
  },
  pane: {
    base: 'gap-2 p-3 rounded-container bg-surface border border-line',
    wide: 'grow basis-0 min-w-0',
  },
  header: {
    base: 'flex-row items-baseline gap-2',
  },
  title: {
    base: 'grow basis-0 min-w-0 truncate text-callout font-semibold text-text',
  },
  count: {
    base: 'shrink-0 text-footnote text-muted tabular-nums',
  },
  search: {
    base: 'self-stretch',
  },
  scroll: {
    base: 'h-60',
  },
  list: {
    base: 'self-stretch',
  },
  empty: {
    base: 'm-auto py-8 text-footnote text-muted',
  },
  moves: {
    base: 'flex-row justify-center gap-2',
    wide: 'flex-col justify-center',
  },
  move: {
    base: '',
  },
} as const;
