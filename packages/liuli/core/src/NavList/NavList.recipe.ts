export const navListParts = {
  frame: 'view',
  header: 'view',
  body: 'scroll',
  footer: 'view',
  root: 'view',
  rule: 'view',
  initial: 'text',
  pill: 'view',
  hint: 'view',
  group: 'button',
  groupLabel: 'text',
  groupChevron: 'vector',
  item: 'button',
  icon: 'vector',
  label: 'text',
  end: 'view',
  current: 'view',
} as const;

/**
 * Sidebar rows: quiet until hovered, the current one on an accent wash. Rows are rounded inside the
 * sidebar's padding rather than ruled, so a long list reads as one column.
 */
export const navListRecipe = {
  root: {
    base: 'gap-0.5',
    /** A column of square marks, centered in the rail. */
    rail: 'items-center',
  },
  /** The header, the rows and the footer: only the rows scroll. */
  frame: {
    base: 'min-h-0 grow',
  },
  header: {
    base: 'shrink-0 pb-2 mb-2 border-b border-line',
    rail: 'items-center',
  },
  body: {
    base: 'grow shrink basis-0 min-h-0',
  },
  footer: {
    base: 'shrink-0 pt-2 mt-2 border-t border-line',
    rail: 'items-center',
  },
  /** Between a rail's sections, where a heading would be. */
  rule: {
    base: 'w-6 h-px my-2 bg-line',
  },
  initial: {
    base: 'text-body font-medium text-muted',
  },
  /** A count on the rail's mark, at its top end. */
  pill: {
    base: 'absolute top-0.5 start-1/2 ms-0.5 min-w-4 h-4 px-1 items-center justify-center rounded-full bg-accent',
    label: 'text-caption font-medium tabular-nums text-on-accent',
  },
  /** Tooltip's bubble, beside a rail's mark or a row whose label is cut. */
  hint: {
    base: 'ms-1 max-w-64 px-3 py-2 rounded-control bg-text shadow-raised transition duration-fast ease-standard starting:opacity-0 exit:opacity-0 motion-safe:starting:-translate-x-1 rtl:motion-safe:starting:translate-x-1',
    text: 'text-footnote text-surface break-words',
  },
  /** Out of the rows' flow and unseen: it exists to be laid out. */
  current: {
    base: 'absolute top-0 start-0 size-px',
  },
  group: {
    base: 'flex-row items-center gap-2 min-h-8 px-3 mt-3 first:mt-0 rounded-control text-start transition-colors duration-fast ease-standard hover:bg-text/5 active:bg-text/8 focus-visible:inset-ring-2 focus-visible:inset-ring-focus focus-visible:inset-ring-2 focus-visible:inset-ring-focus',
  },
  groupLabel: {
    base: 'grow shrink basis-0 min-w-0 text-footnote font-semibold text-muted break-words',
  },
  groupChevron: {
    base: 'size-4 shrink-0 text-muted transition-transform duration-base ease-standard',
    /** Points along the line while the group is closed, mirrored for right-to-left text. */
    closed: '-rotate-90 rtl:rotate-90',
  },
  item: {
    /** Keyboard focus draws the focus ring inside the row, so the sidebar's edge never clips it. */
    base: 'flex-row items-center gap-2 min-h-9 px-3 rounded-control text-start transition-colors duration-fast ease-standard focus-visible:inset-ring-2 focus-visible:inset-ring-focus disabled:opacity-40',
    idle: 'hover:bg-text/5 active:bg-text/8 focus-visible:inset-ring-2 focus-visible:inset-ring-focus',
    /** Item's selected wash, deepening on hover, press and focus. */
    /** A square mark, a little larger than a row's height so the icon has room around it. */
    rail: 'relative size-10 min-h-0 px-0 justify-center',
    selected: 'bg-accent-soft hover:bg-accent/16 active:bg-accent/20 focus-visible:inset-ring-2 focus-visible:inset-ring-focus',
  },
  /** Leading, 20 pt like the label's line, muted until the row is current. */
  icon: {
    base: 'size-5 shrink-0 text-muted',
    selected: 'text-text',
  },
  label: {
    base: 'grow shrink basis-0 truncate text-body text-text',
    selected: 'font-medium',
  },
  end: {
    base: 'shrink-0 text-footnote text-muted',
  },
} as const;
