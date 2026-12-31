import type { MenuItemVariant } from '../Menu/Menu';

export const actionSheetParts = {
  panel: 'dialog',
  grabber: 'view',
  header: 'view',
  title: 'text',
  message: 'scroll',
  description: 'text',
  body: 'scroll',
  actions: 'view',
  item: 'button',
  itemContent: 'view',
  itemIcon: 'vector',
  itemLabel: 'text',
  cancel: 'view',
} as const;

/**
 * A short list of actions, then Cancel apart from them. On a phone it is a sheet on the bottom edge that slides
 * up and drags off; wider, a panel in the middle that fades in, as narrow as a menu.
 */
export const actionSheetRecipe = {
  panel: {
    base: 'gap-2 border border-transparent bg-transparent glass-regular shadow-none',
    /** Clear of every edge and round at every corner; it leaves past the gap under it. */
    sheet: 'mt-auto mb-2 mx-auto max-w-160 max-h-[90vh] px-3 pt-2 pb-3 rounded-[calc(var(--radius-3xl)*1.4)] transition duration-slow ease-spring motion-safe:starting:translate-y-[115%] motion-safe:exit:translate-y-[115%] motion-reduce:starting:opacity-0 motion-reduce:exit:opacity-0',
    /** In the middle, as narrow as a menu. */
    floating: 'w-[90%] max-w-80 max-h-[85vh] p-2 rounded-dialog transition duration-base ease-standard starting:opacity-0 exit:opacity-0 motion-safe:starting:translate-y-2 motion-safe:exit:translate-y-2',
  },
  grabber: {
    base: 'self-center w-9 h-1 rounded-full bg-text/20',
  },
  /** The title, set in to line up with the rows' text. */
  header: {
    base: 'px-3 pt-1 pb-1',
    /** The message comes right under it. */
    described: '-mb-2.5',
  },
  title: {
    base: 'text-footnote font-semibold text-text text-balance break-words',
  },
  /**
   * When the panel reaches its height the message gives way first and scrolls, down to about a line: the rows are
   * the answers and stay in sight. Only then do they scroll too; the title and Cancel never move.
   */
  message: {
    base: 'shrink-[9999] min-h-5',
    sheet: 'overscroll-contain',
  },
  body: {
    base: 'shrink min-h-0',
    sheet: 'overscroll-contain',
  },
  description: {
    base: 'px-3 pb-1 text-footnote text-muted whitespace-pre-line break-words',
    /** With no title above it. */
    first: 'pt-1',
  },
  actions: {
    base: 'self-stretch gap-0.5',
  },
  /** A row: touch height on a phone, a menu's height wider. */
  item: {
    base: 'flex-row items-center self-stretch px-3 py-2 rounded-control text-body text-start transition-colors duration-fast ease-standard hover:bg-text/5 active:bg-text/8 focus-visible:bg-text/8 disabled:opacity-40',
    size: { sheet: 'min-h-control-lg', floating: 'min-h-control-md' },
    variant: {
      default: 'text-text',
      destructive: 'text-danger',
    } satisfies Record<MenuItemVariant, string>,
  },
  /** The icon and label, centered in the row as one, so the icon keeps to the label's first line. */
  itemContent: {
    base: 'grow shrink min-w-0 flex-row items-start gap-3',
  },
  /** On the label's first line, growing with the reader's text; a row without one gets an empty box of the same size, so the labels line up. */
  itemIcon: {
    base: 'size-5 shrink-0',
  },
  itemLabel: {
    base: 'grow shrink min-w-0',
    type: 'text-body break-words',
  },
  /** Cancel stands apart, by its space alone: an opaque line glares on glass. */
  cancel: {
    base: 'self-stretch pt-2 border-t border-transparent contrast-more:border-line-strong',
  },
} as const;
