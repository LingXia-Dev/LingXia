import type { MetadataListLayout } from './MetadataList';

export const metadataListParts = {
  root: 'view',
  item: 'view',
  label: 'text',
  value: 'text',
  content: 'view',
  fold: 'view',
  more: 'button',
  moreLabel: 'text',
  moreIcon: 'vector',
} as const;

/**
 * Labels are quiet and values carry the weight. In rows the list is a grid whose label column is
 * as wide as its widest label, up to 40%, so the values line up; each pair is \`contents\`, a
 * list item with no box of its own. Stacked, each label sits over its value in a grid.
 */
export const metadataListRecipe = {
  root: {
    layout: { rows: 'self-stretch grid grid-cols-[fit-content(40%)_minmax(0,1fr)] gap-x-3 gap-y-2.5', stacked: 'self-stretch grid gap-x-4 gap-y-3' } satisfies Record<MetadataListLayout, string>,
    columns: { 1: 'grid-cols-1', 2: 'grid-cols-2', 3: 'grid-cols-3' } satisfies Record<1 | 2 | 3, string>,
  },
  item: {
    layout: { rows: 'contents', stacked: 'gap-0.5 min-w-0' } satisfies Record<MetadataListLayout, string>,
  },
  label: {
    base: 'text-footnote text-muted',
    layout: { rows: 'pt-0.5', stacked: '' } satisfies Record<MetadataListLayout, string>,
  },
  value: {
    // A long token (an address, a path) breaks inside rather than running past the row.
    base: 'text-body text-text break-words [text-align:match-parent]',
    layout: { rows: 'min-w-0', stacked: '' } satisfies Record<MetadataListLayout, string>,
  },
  content: {
    layout: { rows: 'min-w-0 flex-row items-center', stacked: 'flex-row items-center' } satisfies Record<MetadataListLayout, string>,
  },
  /** The list and its "Show all" below it, at the list's start edge. */
  fold: {
    base: 'self-stretch gap-2',
  },
  /** A quiet text button: the list, not the button, is what the eye is on. Its padding hangs past the start edge so the words line up with the labels. */
  more: {
    base: 'self-start -ms-2 min-h-9 px-2 flex-row items-center gap-1 rounded-control hover:bg-accent/6 active:bg-accent/10 focus-visible:ring-2 focus-visible:ring-focus',
  },
  moreLabel: {
    base: 'text-footnote font-medium text-accent',
  },
  moreIcon: {
    base: 'size-4 text-accent',
  },
} as const;
