import type { FieldSize } from '../Field/Field';

export const searchFieldParts = {
  root: 'view',
  spinner: 'view',
  results: 'text',
  natural: 'text',
  box: 'view',
  icon: 'view',
  entries: 'view',
  editor: 'input',
  clear: 'button',
  matches: 'view',
  match: 'button',
  panel: 'view',
  actions: 'view',
} as const;

/**
 * A search field is a TextInput with the magnifier and a clear button, so its box is TextInput's
 * recipe. What it adds is the spinner that takes the magnifier's place while a search runs, and
 * the line under it that says what was found. With `filters` it draws its own box: the filters as
 * tokens, then the text taking the rest of the line, then the button that adds a filter.
 */
export const searchFieldRecipe = {
  /** Fills a column; in a row it takes its natural width and may shrink below it. */
  root: {
    base: 'self-stretch min-w-0',
  },
  /**
   * Unseen, no taller than nothing: twenty characters of the field's text plus its edges and magnifier,
   * so the field's natural width is a native search input's (about 20 characters) and grows with the text.
   */
  natural: {
    base: 'h-0 overflow-hidden opacity-0 whitespace-nowrap ps-[calc(var(--spacing)*9+1px)] pe-[calc(var(--spacing)*3+1px)]',
    size: { sm: 'text-footnote', md: 'text-body', lg: 'text-callout' } satisfies Record<FieldSize, string>,
  },
  spinner: {
    base: 'size-4 motion-safe:animate-spin',
  },
  results: {
    base: 'mt-1.5 text-footnote text-muted tabular-nums',
    hidden: 'sr-only',
  },
  /** TextInput's box, padded tighter so the tokens sit close to its edge. */
  box: {
    base: 'self-stretch flex-row items-center gap-1.5 p-1 ps-2.5 rounded-control border border-line-strong bg-surface transition duration-fast ease-standard hover:border-muted focus-within:border-accent focus-within:inset-ring-1 focus-within:inset-ring-accent',
    size: { sm: 'min-h-control-sm', md: 'min-h-control-md', lg: 'min-h-control-lg' } satisfies Record<FieldSize, string>,
    disabled: 'bg-text/5 border-text/8 hover:border-text/8',
    /** Floating Liquid Glass search capsule. */
    glass: 'glass-regular rounded-full bg-transparent border-transparent shadow-none',
    /** Inside a padded glass capsule: concentric with it. */
    clustered: 'rounded-full',
  },
  icon: {
    base: 'size-4 shrink-0 text-muted',
  },
  /** The filters and the text between the icon and the buttons, wrapping onto more lines. */
  entries: {
    base: 'grow basis-0 min-w-0 flex-row flex-wrap items-center gap-1.5 min-h-8',
  },
  editor: {
    base: 'grow basis-12 min-w-12 h-8 px-1 bg-transparent text-body text-text placeholder:text-muted disabled:text-faint',
  },
  clear: {
    base: 'size-8 shrink-0 items-center justify-center rounded-full text-muted hover:bg-text/5 active:bg-text/8 focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2',
    icon: 'size-4',
  },
  /** Typed text's matching filters, hung under the box while focus stays in the text. */
  matches: {
    base: 'w-72 max-w-[90vw] p-1 rounded-container border border-line bg-surface-overlay shadow-raised transition duration-fast ease-standard starting:opacity-0 exit:opacity-0 motion-safe:starting:-translate-y-1',
    list: 'gap-0.5',
  },
  match: {
    base: 'flex-row items-center min-h-control-md px-3 py-2 rounded-control text-start text-text hover:bg-text/5 active:bg-text/8 focus-visible:bg-text/8',
    // The row the arrow keys are on, while focus stays in the text.
    active: 'bg-text/8',
    label: 'grow basis-0 min-w-0 text-body break-words',
  },
  panel: {
    base: 'self-stretch gap-3',
    /** The popover's own width: room for four spans of days side by side. */
    width: 'w-80',
  },
  /** Two buttons at the end; labels too long for the panel's width wrap the first under the second's row. */
  actions: {
    base: 'self-stretch flex-row flex-wrap justify-end gap-2',
  },
} as const;
