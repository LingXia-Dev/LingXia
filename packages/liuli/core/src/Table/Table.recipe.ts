import type { Layer } from '../internal/layer';
import type { Density } from '../density';
import type { TableAlign } from './Table';

export const tableParts = {
  summary: 'view',
  more: 'view',
  grip: 'view',
  root: 'view',
  header: 'view',
  heading: 'text',
  sortHeading: 'button',
  sortMark: 'view',
  sortBar: 'view',
  sortGroup: 'view',
  select: 'view',
  selectable: 'view',
  inset: 'view',
  loading: 'view',
  body: 'view',
  rowgroup: 'view',
  row: 'view',
  cell: 'view',
  text: 'text',
  custom: 'view',
  empty: 'view',
  moreRow: 'view',
  childLine: 'view',
  failure: 'view',
  block: 'view',
  lead: 'view',
  leadCell: 'view',
  figure: 'view',
  pairs: 'view',
  pair: 'view',
  pairHeading: 'text',
  pairValue: 'text',
  measure: 'view',
  sample: 'text',
  scroll: 'scroll',
  pin: 'view',
  disclosure: 'button',
  chevron: 'vector',
  detail: 'view',
  group: 'view',
  toolbar: 'view',
  resize: 'view',
} as const;

/**
 * A quiet table: headings in muted footnote type over a hairline, rows divided by fainter
 * ones, no stripes. Each row is a grid of the same tracks. A pressable row lands on a `button`.
 */
export const tableRecipe = {
  root: {
    base: 'self-stretch overflow-hidden rounded-container border border-line',
    layer: { page: 'bg-surface', overlay: 'bg-surface-overlay' } satisfies Record<Layer, string>,
  },
  header: {
    base: 'grid items-center gap-x-3',
    /** The hairline under the headings, on the headings or on the line that holds them and the checkbox for all. */
    line: 'border-b border-line self-stretch',
    grow: 'grow shrink min-w-0',
    select: 'flex-row items-stretch',
    density: { comfortable: 'min-h-control-md', compact: 'min-h-control-sm' } satisfies Record<Density, string>,
    // The rows pass under a heading that stays, so it carries the table's surface.
    layer: { page: 'bg-surface', overlay: 'bg-surface-overlay' } satisfies Record<Layer, string>,
    sticky: 'sticky top-0 z-10',
  },
  /** The row's sides: its own inset, or, after a row's checkbox, the gap a column keeps from the next. */
  inset: {
    full: 'px-4',
    afterSelect: 'ps-3 pe-4',
    /** The sort bar after the checkbox for all, whose cell brings its own start inset. */
    select: 'pe-4',
  },
  /** A row's checkbox, in its own cell before the row's grid, centered on the row or the whole record. */
  select: {
    base: 'shrink-0 flex-row items-center justify-center gap-1 ps-4',
  },
  /** The button at a row's start that shows its details or its own rows; a row with none keeps its room. */
  disclosure: {
    base: 'w-6 self-stretch shrink-0 items-center justify-center rounded-control hover:bg-text/5 active:bg-text/8 focus-visible:inset-ring-2 focus-visible:inset-ring-focus',
    slot: 'w-6 shrink-0',
  },
  chevron: {
    base: 'size-4 shrink-0 text-muted transition-transform duration-base ease-standard',
    /** Points along the line while the row is collapsed, mirrored for right-to-left text. */
    closed: '-rotate-90 rtl:rotate-90',
  },
  /** An expanded row's details, under it and set in to its first column. */
  detail: {
    base: 'items-stretch pb-3',
    /** Scrolling sideways: as wide as the table and held at its start, so the details do not scroll away. */
    held: 'sticky start-0',
  },
  /** A group's heading row: its name and how many rows it holds, on a quiet band. */
  group: {
    base: 'flex-row items-baseline gap-2 self-stretch py-1.5 bg-surface-sunken',
    header: 'min-w-0 flex-row items-baseline gap-2',
    label: 'min-w-0 text-footnote font-semibold text-text break-words',
    count: 'shrink-0 text-footnote text-muted tabular-nums',
  },
  /** Over the headings: how many rows are checked and what to do with them, and the Columns menu at the end. */
  toolbar: {
    base: 'flex-row items-center gap-2 py-1 min-h-control-md border-b border-line self-stretch',
    bulk: 'flex-row flex-wrap items-center gap-2 grow shrink min-w-0',
    count: 'text-footnote font-medium text-text tabular-nums',
    end: 'flex-row items-center gap-1 ms-auto',
  },
  /** A resizable heading's end edge, over the gap to the next column: a drag or the arrow keys change the width. */
  resize: {
    heading: 'relative self-stretch justify-center',
    handle: 'absolute inset-y-0 end-0 w-3 -me-3 items-center cursor-col-resize',
    line: 'h-full w-0.5 transition-colors duration-fast ease-standard',
    state: { rest: 'bg-transparent', hover: 'bg-line-strong', held: 'bg-accent' },
  },
  /** A selectable row: the checkbox's cell, then the row; the checked tint covers both. */
  selectable: {
    base: 'flex-row items-stretch self-stretch',
    checked: 'bg-accent-soft',
    rest: 'grow shrink min-w-0',
  },
  heading: {
    base: 'text-footnote font-medium text-muted',
    align: { start: 'text-start', end: 'text-end' } satisfies Record<TableAlign, string>,
    /** The column the rows are ordered by reads in the text color. */
    sorted: 'text-text',
  },
  /** A heading that orders the rows: its words and a mark, the whole heading height pressable, padded into the row's inset. */
  sortHeading: {
    base: 'flex-row items-center gap-1 self-stretch -mx-1 px-1 rounded-control hover:bg-text/5 active:bg-text/8 focus-visible:inset-ring-2 focus-visible:inset-ring-focus',
    align: { start: 'justify-start', end: 'justify-end' } satisfies Record<TableAlign, string>,
  },
  sortMark: {
    base: 'size-3.5 shrink-0',
    on: 'text-text',
    off: 'text-faint',
  },
  /** Stacked: the sort menu's trigger and the order's button at the top of the records, over the hairline the heading would draw. */
  /** Each column's summary, under its heading: a total, in the text color so it reads as a result. */
  summary: {
    base: 'grid items-center gap-x-3',
    text: 'text-footnote font-semibold text-text tabular-nums',
    /** Stacked: each summary beside its heading, in a line under the sort bar. */
    stacked: 'flex-row flex-wrap gap-x-4 gap-y-1 py-2 border-b border-line self-stretch',
    pair: 'flex-row items-baseline gap-1.5',
  },
  sortBar: {
    base: 'flex-row items-center gap-3 py-1 border-b border-line self-stretch',
  },
  sortGroup: {
    base: 'flex-row items-center gap-1',
  },
  body: {
    base: 'self-stretch divide-y divide-line',
    /** A capped body builds only the rows near the screen; each but the last draws its rule below, as a list has no dividers and a rule above would double the heading's. */
    list: 'self-stretch',
    row: 'self-stretch',
    divided: 'border-b border-line',
  },
  /** The button at a row's end that opens its menu, and its room under the headings: tighter with a mouse. */
  more: {
    base: 'shrink-0 items-center justify-center',
    pointer: { fine: 'w-9 pe-1', coarse: 'w-11 pe-2' },
  },
  /** The room a row's reorder grip takes at its end, kept over the headings and summaries too. */
  grip: {
    slot: 'shrink-0 w-10',
  },
  rowgroup: {
    base: 'self-stretch',
  },
  row: {
    base: 'grid items-center gap-x-3 self-stretch text-start',
    density: { comfortable: 'min-h-11 py-2', compact: 'min-h-9 py-1.5' } satisfies Record<Density, string>,
    pressable: 'transition-colors duration-fast ease-standard',
    idle: 'hover:bg-text/5 active:bg-text/8 focus-visible:inset-ring-2 focus-visible:inset-ring-focus',
    selected: 'bg-accent-soft hover:bg-accent/16 active:bg-accent/20 focus-visible:inset-ring-2 focus-visible:inset-ring-focus',
  },
  /** `layout="scroll"`: the columns scroll sideways inside the table's border. */
  scroll: {
    base: 'self-stretch overflow-x-auto',
    content: 'items-stretch',
  },
  /** The first column, and a row's checkbox, held at the start while the rest scroll under them. */
  pin: {
    base: 'sticky z-[1]',
    select: 'start-0',
    // Held where it rests, its background reaching back over the inset before it, so nothing scrolls by on either side of it.
    // Stretched to the row's height, so a taller cell scrolling under it does not show above or below, its content
    // centered as the grid centers the others. After the checkbox cell, held at that cell's measured width.
    first: { full: 'start-0 -ms-4 ps-4 self-stretch justify-center', afterSelect: '-ms-3 ps-3 self-stretch justify-center' },
    layer: { page: 'bg-surface', overlay: 'bg-surface-overlay' } satisfies Record<Layer, string>,
    selected: 'bg-accent-soft',
  },
  cell: {
    // The text takes the cell's width, so a long value wraps inside its column.
    base: 'min-w-0 items-stretch',
  },
  text: {
    // Whole words, so that stacked the longest one is what pushes the figure to the next line.
    base: 'text-body text-text break-words',
    lead: 'font-medium',
    align: { start: 'text-start', end: 'text-end tabular-nums whitespace-nowrap' } satisfies Record<TableAlign, string>,
  },
  custom: {
    base: 'min-w-0 flex-row items-center',
    align: { start: 'justify-start', end: 'justify-end' } satisfies Record<TableAlign, string>,
  },
  // Stacked: one block a record. Its first line holds the leading field and, at the end edge, the
  // number, so numbers still line up down the table; the other fields wrap under it by whole pairs.
  block: {
    base: 'gap-1 self-stretch text-start',
    density: { comfortable: 'min-h-11 py-2.5 justify-center', compact: 'min-h-9 py-1.5 justify-center' } satisfies Record<Density, string>,
  },
  lead: {
    // The figure wraps under the name only when the name's longest word and the figure cannot
    // share the line, as at large text.
    base: 'flex-row flex-wrap items-baseline gap-x-3 gap-y-1 self-stretch',
    /** Loading bars, which have no words to wrap: at accessibility text sizes the figure bar goes under. */
    large: 'gap-1 self-stretch',
  },
  leadCell: {
    // From nothing, but never under its longest word: that is what wraps the figure. Never over the line.
    base: 'flex-1 max-w-full items-stretch',
  },
  figure: {
    base: 'shrink-0',
  },
  pairs: {
    base: 'flex-row flex-wrap items-center gap-x-4 gap-y-0.5 self-stretch',
  },
  pair: {
    base: 'flex-row gap-x-1.5 max-w-full',
    /** Beside words, on their first line; a cell of its own may have none, such as a bar. */
    text: 'items-baseline',
    custom: 'items-center',
  },
  pairHeading: {
    base: 'shrink-0 text-footnote text-muted',
  },
  pairValue: {
    base: 'shrink min-w-0 text-footnote text-text break-words',
  },
  /** Placeholder bars while the rows load: text bars of varied widths, a number's short and at the end. */
  loading: {
    width: { long: 'w-3/4', half: 'w-1/2', most: 'w-2/3', short: 'w-2/5' },
    end: 'self-end w-14',
    /** The rows divide themselves, as the loaded ones do, without the placeholder group's own gap. */
    group: 'gap-0',
    figure: 'shrink-0 w-16',
    /** At accessibility text sizes, under the name bar, as the loaded figure goes. */
    figureUnder: 'self-start w-16',
    /** The bone's shape; its size is the small checkbox's own box, so the two match at every text size. */
    box: 'rounded-[calc(var(--radius-checkbox)*0.8)]',
  },
  /** No rows: the line, and under it a quieter hint. */
  empty: {
    base: 'items-center gap-0.5 px-4 py-6',
    label: 'max-w-full text-body text-muted text-center break-words',
    hint: 'max-w-full text-footnote text-muted text-center break-words',
  },
  /** The row after the last while more load: a spinner and words, or what failed and a retry. */
  moreRow: {
    base: 'flex-row items-center justify-center gap-2 py-3',
    spinner: 'size-4',
    text: 'min-w-0 text-footnote text-muted break-words',
  },
  /** The rows could not be shown: an error mark over the words, and the retry button centered under them. */
  childLine: {
    base: 'flex-row items-center gap-2 py-2',
    text: 'min-w-0 text-footnote text-muted break-words',
  },
  failure: {
    base: 'items-center gap-2 px-4 py-6',
    icon: 'text-danger',
    message: 'max-w-full text-center text-body text-text break-words',
    action: 'self-stretch flex-row justify-center pt-1',
  },
  /** A line of body type measured and never seen: how wide a character is at the reader's text size. */
  measure: {
    base: 'absolute size-0 overflow-hidden flex-row',
    sample: 'shrink-0 whitespace-nowrap text-body tabular-nums',
  },
} as const;
