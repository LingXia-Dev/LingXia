import type { Density } from '../density';

export const treeListParts = {
  root: 'view',
  row: 'button',
  chevron: 'vector',
  spacer: 'view',
  icon: 'vector',
  startContent: 'view',
  label: 'text',
  words: 'view',
  description: 'text',
  end: 'text',
  item: 'view',
  endContent: 'view',
  guide: 'view',
} as const;

/** Rows like NavList's, set in by their depth; a branch carries a chevron that turns when it opens. */
export const treeListRecipe = {
  root: {
    base: '',
    density: { comfortable: 'gap-0.5', compact: 'gap-px' } satisfies Record<Density, string>,
  },
  row: {
    base: 'flex-row items-center gap-1.5 pe-3 rounded-control text-start transition-colors duration-fast ease-standard focus-visible:inset-ring-2 focus-visible:inset-ring-focus disabled:opacity-40',
    idle: 'hover:bg-text/5 active:bg-text/8 focus-visible:bg-text/8',
    selected: 'bg-accent-soft hover:bg-accent/16 active:bg-accent/20 focus-visible:bg-accent/20',
    /** Inside a row with its own end content, which carries the fill. */
    inItem: 'grow basis-0 min-w-0 active:bg-text/8',
    density: { comfortable: 'min-h-9', compact: 'min-h-7' } satisfies Record<Density, string>,
    described: { comfortable: 'py-1.5', compact: 'py-1' } satisfies Record<Density, string>,
    guided: 'relative',
    /** 22 px a level (chevron 16 px + gap 6 px), to six levels; deeper rows stay at the sixth. */
    level: { 1: 'ps-2', 2: 'ps-7.5', 3: 'ps-13', 4: 'ps-18.5', 5: 'ps-24', 6: 'ps-29.5' } satisfies Record<1 | 2 | 3 | 4 | 5 | 6, string>,
  },
  chevron: {
    base: 'size-4 shrink-0 text-muted transition-transform duration-base ease-standard',
    /** Points along the line while the branch is closed, mirrored for right-to-left text. */
    closed: '-rotate-90 rtl:rotate-90',
  },
  /** A leaf keeps the chevron's width, so labels line up down a level. */
  spacer: {
    base: 'size-4 shrink-0',
  },
  icon: {
    base: 'size-4 shrink-0 text-muted',
  },
  startContent: {
    base: 'shrink-0 flex-row items-center',
  },
  label: {
    base: 'grow shrink basis-0 truncate text-body text-text',
    stacked: 'truncate text-body text-text',
    selected: 'font-medium',
  },
  /** The label over its description. */
  words: {
    base: 'grow shrink basis-0 min-w-0',
  },
  description: {
    base: 'truncate text-footnote text-muted',
  },
  end: {
    base: 'shrink-0 text-footnote text-muted tabular-nums',
  },
  item: {
    base: 'flex-row items-center pe-1.5 rounded-control transition-colors duration-fast ease-standard',
    idle: 'hover:bg-text/5',
    selected: 'bg-accent-soft',
  },
  endContent: {
    base: 'shrink-0 flex-row items-center gap-1',
  },
  /**
   * A hairline centered under a parent's chevron, through the gap to the next row; the last child's stops at
   * its own bottom edge. One per level, to five.
   */
  guide: {
    base: 'absolute w-px bg-line',
    through: 'top-0 -bottom-0.5',
    last: 'top-0 bottom-0',
    level: { 1: 'start-[calc(var(--spacing)*4-0.5px)]', 2: 'start-[calc(var(--spacing)*9.5-0.5px)]', 3: 'start-[calc(var(--spacing)*15-0.5px)]', 4: 'start-[calc(var(--spacing)*20.5-0.5px)]', 5: 'start-[calc(var(--spacing)*26-0.5px)]' } satisfies Record<1 | 2 | 3 | 4 | 5, string>,
  },
} as const;
