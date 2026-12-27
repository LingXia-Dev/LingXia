import type { LogLevel } from './LogStream';
import type { AnsiColor } from './ansi';

export const logStreamParts = {
  root: 'view',
  toolbar: 'view',
  search: 'SearchField',
  frame: 'view',
  list: 'list',
  row: 'text',
  time: 'span',
  level: 'span',
  source: 'span',
  text: 'span',
  match: 'span',
  empty: 'text',
} as const;

/**
 * A log reads in the platform's fixed-width face, one line per row, on a sunken well; a level that needs
 * attention tints its row, so errors stand out while scrolling past. Lines wrap: a phone shows all of one.
 */
export const logStreamRecipe = {
  root: {
    base: 'gap-2',
  },
  toolbar: {
    base: 'flex-row flex-wrap items-center gap-2',
  },
  /** Takes the toolbar's spare width; on a phone it wraps under the toggles. */
  search: {
    base: 'grow basis-40',
  },
  frame: {
    base: 'h-80 overflow-hidden rounded-control border border-line bg-text/4',
  },
  list: {
    base: 'grow basis-0 min-h-0 py-2',
    /** Scrolled down from the first line: the top edge fades, so a line cut there reads as more above. */
    more: 'mask-[linear-gradient(to_bottom,transparent_0,#000_1.5rem)]',
  },
  row: {
    base: 'px-3 py-0.5 font-mono text-caption text-text break-words',
    level: {
      debug: '',
      info: '',
      warn: 'bg-warning-soft',
      error: 'bg-danger-soft',
    } satisfies Record<LogLevel, string>,
  },
  time: {
    base: 'text-muted tabular-nums',
  },
  level: {
    base: 'font-semibold',
    level: {
      debug: 'text-muted',
      info: 'text-accent',
      // High contrast holds text to 7:1, which warning on its soft tint misses; the row's tint still marks the level.
      warn: 'text-warning contrast-more:text-text',
      error: 'text-danger',
    } satisfies Record<LogLevel, string>,
  },
  source: {
    base: 'text-muted',
  },
  text: {
    bold: 'font-semibold',
    dim: 'text-muted',
    color: {
      muted: 'text-muted',
      danger: 'text-danger',
      success: 'text-success',
      warning: 'text-warning',
      accent: 'text-accent',
      magenta: 'text-chart-5',
      info: 'text-info',
    } satisfies Record<AnsiColor, string>,
  },
  match: {
    base: 'bg-accent-soft text-text',
  },
  empty: {
    base: 'm-auto px-4 text-center text-footnote text-muted',
  },
} as const;
