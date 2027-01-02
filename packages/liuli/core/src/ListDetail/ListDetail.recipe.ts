import type { ListDetailContentWidth } from './ListDetail';

export const listDetailParts = {
  root: 'view',
  list: 'view',
  detail: 'view',
  back: 'view',
  scroll: 'scroll',
  listInner: 'view',
  detailInner: 'view',
  placeholder: 'view',
  actions: 'view',
  sidebar: 'button',
  handle: 'view',
  handleLine: 'view',
} as const;

/**
 * A list and its detail on the page's floor, parted by a hairline, each scrolling on its own. The detail is
 * capped so a line stays readable, and starts a fixed gutter from the hairline, so a wider window adds
 * room on the far side. On a phone one pane takes the width inside the page gutter, the detail under its
 * way back.
 */
export const listDetailRecipe = {
  root: {
    base: 'grow min-h-0',
    regular: 'flex-row overflow-hidden',
    // A pane that slides is cut at the root's own edge, and all three are one opaque ground meanwhile.
    compact: 'overflow-hidden bg-canvas',
  },
  /**
   * The list. On a phone it stays mounted while the detail covers it, so its scroll survives; it gives
   * way a quarter of its width and comes back from there. Reduced motion changes panes at once.
   */
  list: {
    base: 'min-h-0',
    regular: 'relative border-e border-line',
    side: 'shrink',
    fold: 'shrink-0',
    compact: 'grow shrink basis-0 bg-canvas',
    transition: 'transition-transform duration-slow ease-standard',
    // A scroll with no layout loses its range and clamps to the top.
    hidden: 'absolute inset-y-0 start-0 opacity-0 pointer-events-none',
    returning: 'motion-safe:starting:-translate-x-1/4 rtl:motion-safe:starting:translate-x-1/4',
  },
  /** The detail. On a phone it is pushed in from the end edge and leaves the same way. */
  detail: {
    base: 'grow min-w-0 min-h-0',
    reserved: 'shrink-0 max-w-full',
    fill: 'shrink basis-0',
    // Dropping the transition on widening would play the compact exit.
    transition: 'transition-transform duration-slow ease-standard',
    compact: 'bg-canvas motion-safe:exit:translate-x-full rtl:motion-safe:exit:-translate-x-full',
    entering: 'motion-safe:starting:translate-x-full rtl:motion-safe:starting:-translate-x-full',
    hidden: 'absolute inset-0 opacity-0 pointer-events-none',
  },
  /** Phone: the way back, over the detail and outside its scroll. */
  back: {
    // The pressed pill keeps 8 pt clear of the pane's edges; the chevron's stroke still starts on the
    // content's 16 pt edge: 8 + border 1 + padding 1.67 + the chevron's own inset in its box (5.33).
    base: 'shrink-0 flex-row items-center gap-2 ps-2 pe-4 pt-2',
    button: 'ps-[calc(var(--spacing)*0.4175)]',
  },
  /** Each pane scrolls on its own. */
  scroll: {
    base: 'grow',
  },
  listInner: {
    base: 'gap-4',
    regular: 'px-3 py-4',
    compact: 'px-4 pt-2 pb-8',
  },
  detailInner: {
    base: 'w-full self-start',
    narrow: 'px-4 pt-6 pb-12 gap-8',
    regular: 'ps-10 pe-8 pt-6 pb-12 gap-8',
    compact: 'px-4 pt-2 pb-8 gap-6',
    // With the list hidden: room in the start gutter for the sidebar button, level with the detail's first line.
    collapsible: 'ps-14',
    width: { prose: 'max-w-196', wide: 'max-w-256', full: '' } satisfies Record<ListDetailContentWidth, string>,
  },
  /** Wide screen: the button that hides the list, at its top end, and shows it again from the detail's start gutter; outside the scrolls. */
  sidebar: {
    inList: 'absolute top-5 end-3',
    inDetail: 'absolute top-5 start-3',
  },
  /** Wide screen, nothing chosen: the placeholder, centered in the pane. */
  placeholder: {
    base: 'grow items-center justify-center py-8',
    narrow: 'px-4',
    regular: 'px-8',
  },
  /** The record's actions, under its scroll behind a hairline, starting on the detail's own edge. */
  actions: {
    base: 'flex-row flex-wrap items-center gap-2 border-t border-line',
    narrow: 'px-4 py-3',
    regular: 'ps-10 pe-8 py-3',
    compact: 'px-4 pt-3 pb-1',
  },
  /** With `resizable`, the list's end edge: a strip over the hairline that a drag or the arrow keys move. */
  handle: {
    base: 'absolute inset-y-0 end-0 w-3 -me-2 items-center cursor-col-resize',
  },
  /** The edge lights while a pointer is over it, and takes the accent while held. */
  handleLine: {
    base: 'h-full w-0.5 me-px transition-colors duration-fast ease-standard',
    state: { rest: 'bg-transparent', hover: 'bg-line-strong', held: 'bg-accent' },
  },
} as const;
